//! Shrink PDFs without touching text, fonts or vector art. Only embedded photos are re-encoded
//! (and downsampled when they carry more detail than the page can show); identical streams are
//! merged, unused objects dropped and the file structure packed into compressed object streams.
use crate::engine::{self, Output, Pixels, R};
use fast_image_resize as fir;
use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId, SaveOptions, Stream};
use rayon::prelude::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

const MAX_DECODED: usize = 400 * 1024 * 1024;

pub struct Settings {
    pub quality: u8,
    /// Highest image resolution kept, in pixels per inch of the largest page. 0 keeps every pixel.
    pub max_ppi: u32,
    pub grayscale: bool,
    pub strip: bool,
    /// Leave every image exactly as it is; only the structure is packed.
    pub lossless: bool,
}

impl Settings {
    pub fn from(o: &Value) -> Settings {
        let p = &o["pdf"];
        Settings {
            quality: p["quality"].as_u64().unwrap_or(75).clamp(10, 100) as u8,
            max_ppi: p["maxPpi"].as_u64().unwrap_or(150).min(1200) as u32,
            grayscale: p["grayscale"].as_bool().unwrap_or(false),
            strip: p["strip"].as_bool().unwrap_or(true),
            lossless: p["lossless"].as_bool().unwrap_or(false),
        }
    }
}

pub fn is_pdf(b: &[u8]) -> bool {
    b.len() > 5 && b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
}

fn load(b: &[u8]) -> R<Document> {
    // Locked files are left alone: rewriting them would silently drop their protection.
    if b.windows(8).any(|w| w == b"/Encrypt") {
        return Err("This PDF is password-protected or locked, so it can't be compressed.".into());
    }
    let mut o = LoadOptions::default();
    o.max_decompressed_size = Some(MAX_DECODED);
    Document::load_mem_with_options(b, o).map_err(|e| format!("This PDF can't be read: {e}"))
}

fn num(o: &Object) -> Option<f32> {
    o.as_float().ok().or_else(|| o.as_i64().ok().map(|i| i as f32))
}

/// Page size in points, following inherited MediaBox entries up the page tree.
fn page_size(doc: &Document, mut id: ObjectId) -> Option<(f32, f32)> {
    for _ in 0..32 {
        let d = doc.get_object(id).ok()?.as_dict().ok()?;
        if let Ok(b) = d.get(b"MediaBox").and_then(|o| doc.dereference(o).map(|(_, o)| o)).and_then(|o| o.as_array()) {
            let v: Vec<f32> = b.iter().filter_map(num).collect();
            if v.len() == 4 {
                return Some(((v[2] - v[0]).abs(), (v[3] - v[1]).abs()));
            }
        }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

pub fn inspect(b: &[u8]) -> R<Value> {
    let doc = load(b)?;
    let pages = doc.get_pages();
    let (w, h) = pages.values().next().and_then(|&id| page_size(&doc, id)).unwrap_or((612.0, 792.0));
    let images = doc.objects.values().filter(|o| is_image(o)).count();
    Ok(json!({
        "kind": "pdf", "format": "pdf", "pages": pages.len(), "images": images, "bytes": b.len(),
        "pageWidth": w.round(), "pageHeight": h.round(), "width": 0, "height": 0, "hasAlpha": false, "thumbnail": null,
    }))
}

fn is_image(o: &Object) -> bool {
    matches!(o, Object::Stream(s) if s.dict.get(b"Subtype").and_then(|v| v.as_name()).ok() == Some(b"Image"))
}

fn filters(d: &Dictionary) -> Vec<Vec<u8>> {
    match d.get(b"Filter") {
        Ok(Object::Name(n)) => vec![n.clone()],
        Ok(Object::Array(a)) => a.iter().filter_map(|o| o.as_name().ok().map(|n| n.to_vec())).collect(),
        _ => vec![],
    }
}

/// Number of colour components, for the colour spaces it is safe to re-encode as JPEG.
fn components(doc: &Document, d: &Dictionary) -> Option<usize> {
    let cs = doc.dereference(d.get(b"ColorSpace").ok()?).ok()?.1;
    match cs {
        Object::Name(n) => match n.as_slice() {
            b"DeviceRGB" | b"CalRGB" => Some(3),
            b"DeviceGray" | b"CalGray" => Some(1),
            _ => None,
        },
        Object::Array(a) => match a.first()?.as_name().ok()? {
            b"ICCBased" => match doc.dereference(a.get(1)?).ok()?.1 {
                Object::Stream(s) => match s.dict.get(b"N").ok()?.as_i64().ok()? {
                    3 => Some(3),
                    1 => Some(1),
                    _ => None,
                },
                _ => None,
            },
            b"CalRGB" => Some(3),
            b"CalGray" => Some(1),
            _ => None,
        },
        _ => None,
    }
}

struct Candidate {
    id: ObjectId,
    stream: Stream,
    comps: usize,
    keep_size: bool,
}

/// Pixels of an image the engine knows how to rewrite, or None to leave it untouched.
fn pixels(c: &Candidate) -> Option<(Vec<u8>, u32, u32, bool)> {
    let d = &c.stream.dict;
    let w = d.get(b"Width").ok()?.as_i64().ok()? as u32;
    let h = d.get(b"Height").ok()?.as_i64().ok()? as u32;
    if w == 0 || h == 0 || (w as u64 * h as u64) > engine::MAX_PIXELS {
        return None;
    }
    let f = filters(d);
    if f.last().map(|n| n.as_slice()) == Some(b"DCTDecode") {
        if f.len() != 1 {
            return None;
        }
        let img = image::load_from_memory_with_format(&c.stream.content, image::ImageFormat::Jpeg).ok()?;
        let data = match (c.comps, img.color().channel_count()) {
            (3, 3) => img.to_rgb8().into_raw(),
            (1, 1) => img.to_luma8().into_raw(),
            _ => return None,
        };
        return (img.width() == w && img.height() == h).then_some((data, w, h, true));
    }
    if f.iter().any(|n| !matches!(n.as_slice(), b"FlateDecode" | b"Fl" | b"LZWDecode" | b"LZW" | b"ASCII85Decode" | b"A85" | b"ASCIIHexDecode" | b"AHx" | b"RunLengthDecode" | b"RL")) {
        return None; // JPEG 2000, JBIG2 and fax images stay as they are
    }
    let need = w as usize * h as usize * c.comps;
    let mut raw = c.stream.decompressed_content_with_limit(need + 4096).ok()?;
    if raw.len() < need {
        return None;
    }
    raw.truncate(need);
    // Flat graphics (logos, charts, screenshots) would blur as JPEG; leave them lossless.
    (!few_colors(&raw, c.comps)).then_some((raw, w, h, false))
}

fn few_colors(raw: &[u8], comps: usize) -> bool {
    let px = raw.len() / comps;
    let step = (px / 65_536).max(1);
    let mut seen = HashSet::new();
    for i in (0..px).step_by(step) {
        let p = &raw[i * comps..i * comps + comps];
        seen.insert(p.iter().fold(0u32, |a, &v| a << 8 | v as u32));
        if seen.len() > 512 {
            return false;
        }
    }
    true
}

/// True when a colour image is really grey (a scan of a black-and-white page, say).
fn looks_gray(rgb: &[u8]) -> bool {
    let px = rgb.len() / 3;
    let step = (px / 200_000).max(1);
    (0..px).step_by(step).all(|i| {
        let p = &rgb[i * 3..i * 3 + 3];
        p[0].abs_diff(p[1]) <= 8 && p[1].abs_diff(p[2]) <= 8 && p[0].abs_diff(p[2]) <= 8
    })
}

fn to_gray(rgb: &[u8]) -> Vec<u8> {
    rgb.chunks_exact(3).map(|p| ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8).collect()
}

fn resize(data: &[u8], comps: usize, w: u32, h: u32, nw: u32, nh: u32) -> Option<Vec<u8>> {
    let rgba: Vec<u8> = match comps {
        3 => data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        _ => data.iter().flat_map(|&v| [v, v, v, 255]).collect(),
    };
    let out = engine::resize(&Pixels { data: rgba, width: w, height: h }, nw, nh, fir::FilterType::Lanczos3).ok()?;
    Some(match comps {
        3 => out.data.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
        _ => out.data.chunks_exact(4).map(|p| p[0]).collect(),
    })
}

fn jpeg(data: &[u8], comps: usize, w: u32, h: u32, q: u8) -> Option<Vec<u8>> {
    std::panic::catch_unwind(|| -> std::io::Result<Vec<u8>> {
        let cs = if comps == 3 { mozjpeg::ColorSpace::JCS_RGB } else { mozjpeg::ColorSpace::JCS_GRAYSCALE };
        let mut c = mozjpeg::Compress::new(cs);
        c.set_size(w as usize, h as usize);
        c.set_quality(q as f32);
        if comps == 3 {
            let s = if q >= 90 { (1, 1) } else { (2, 2) };
            c.set_chroma_sampling_pixel_sizes(s, s);
        }
        c.set_progressive_mode();
        c.set_optimize_coding(true);
        let mut c = c.start_compress(Vec::new())?;
        c.write_scanlines(data)?;
        c.finish()
    })
    .ok()?
    .ok()
}

/// The re-encoded image, or None when it would not be meaningfully smaller.
fn shrink(c: &Candidate, s: &Settings, cap: u32) -> Option<Stream> {
    let (mut data, w, h, _) = pixels(c)?;
    let mut comps = c.comps;
    if comps == 3 && (s.grayscale || looks_gray(&data)) {
        data = to_gray(&data);
        comps = 1;
    }
    let (mut nw, mut nh) = (w, h);
    if cap > 0 && w.max(h) > cap && !c.keep_size {
        let k = cap as f64 / w.max(h) as f64;
        nw = ((w as f64 * k).round() as u32).max(1);
        nh = ((h as f64 * k).round() as u32).max(1);
        data = resize(&data, comps, w, h, nw, nh)?;
    }
    let out = jpeg(&data, comps, nw, nh, s.quality)?;
    let old = c.stream.content.len();
    if out.len() as f64 > old as f64 * 0.95 {
        return None;
    }
    let mut d = c.stream.dict.clone();
    d.set("Filter", Object::Name(b"DCTDecode".to_vec()));
    d.remove(b"DecodeParms");
    d.set("Width", nw as i64);
    d.set("Height", nh as i64);
    d.set("BitsPerComponent", 8);
    if comps != c.comps {
        d.set("ColorSpace", Object::Name(b"DeviceGray".to_vec()));
    }
    let mut st = Stream::new(d, out);
    st.allows_compression = false;
    Some(st)
}

fn replace_refs(o: &mut Object, map: &HashMap<ObjectId, ObjectId>) {
    match o {
        Object::Reference(id) => {
            if let Some(t) = map.get(id) {
                *id = *t;
            }
        }
        Object::Array(a) => a.iter_mut().for_each(|v| replace_refs(v, map)),
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, v)| replace_refs(v, map)),
        Object::Stream(s) => s.dict.iter_mut().for_each(|(_, v)| replace_refs(v, map)),
        _ => {}
    }
}

/// Points every reference to a duplicate stream (fonts and images repeated by merged files) at one copy.
fn merge_duplicates(doc: &mut Document) -> usize {
    let mut first: HashMap<(u64, usize), Vec<ObjectId>> = HashMap::new();
    let mut map = HashMap::new();
    for (id, o) in &doc.objects {
        let Object::Stream(s) = o else { continue };
        if matches!(s.dict.get(b"Type").and_then(|t| t.as_name()).ok(), Some(b"XRef" | b"ObjStm" | b"Metadata")) {
            continue;
        }
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        s.content.hash(&mut h);
        format!("{:?}", s.dict).hash(&mut h);
        let key = (h.finish(), s.content.len());
        let same = first.get(&key).and_then(|ids| {
            ids.iter().find(|k| matches!(doc.objects.get(k), Some(Object::Stream(t)) if t.content == s.content && format!("{:?}", t.dict) == format!("{:?}", s.dict)))
        });
        match same {
            Some(&k) => {
                map.insert(*id, k);
            }
            None => first.entry(key).or_default().push(*id),
        }
    }
    if !map.is_empty() {
        doc.objects.values_mut().for_each(|o| replace_refs(o, &map));
        doc.trailer.iter_mut().for_each(|(_, v)| replace_refs(v, &map));
    }
    map.len()
}

fn strip_hidden(doc: &mut Document) {
    if let Ok(c) = doc.catalog_mut() {
        c.remove(b"Metadata");
        c.remove(b"PieceInfo");
    }
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for id in pages {
        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(id) {
            d.remove(b"Thumb");
            d.remove(b"PieceInfo");
        }
    }
}

pub fn compress(b: &[u8], o: &Value) -> R<Output> {
    let started = Instant::now();
    let s = Settings::from(o);
    let mut doc = load(b)?;
    let pages = doc.get_pages();
    let longest = pages.values().filter_map(|&id| page_size(&doc, id)).map(|(w, h)| w.max(h)).fold(0.0, f32::max);
    let longest = if longest > 0.0 { longest } else { 842.0 };
    let cap = if s.max_ppi == 0 { 0 } else { (s.max_ppi as f32 * longest / 72.0).ceil() as u32 };

    // Soft masks and stencil masks are used by other images; they keep their exact pixels.
    let mut masks = HashSet::new();
    for o in doc.objects.values() {
        if let Object::Stream(st) = o {
            for k in [b"SMask".as_slice(), b"Mask"] {
                if let Ok(r) = st.dict.get(k).and_then(|v| v.as_reference()) {
                    masks.insert(r);
                }
            }
        }
    }
    let total = doc.objects.values().filter(|o| is_image(o)).count();
    let mut shrunk = 0;
    if !s.lossless {
        let candidates: Vec<Candidate> = doc
            .objects
            .iter()
            .filter(|(id, o)| is_image(o) && !masks.contains(id))
            .filter_map(|(id, o)| {
                let Object::Stream(st) = o else { return None };
                let d = &st.dict;
                if d.get(b"ImageMask").and_then(|v| v.as_bool()).unwrap_or(false)
                    || d.get(b"Decode").is_ok()
                    || d.get(b"BitsPerComponent").and_then(|v| v.as_i64()).ok() != Some(8)
                {
                    return None;
                }
                let comps = components(&doc, d)?;
                Some(Candidate { id: *id, stream: st.clone(), comps, keep_size: d.get(b"SMask").is_ok() })
            })
            .collect();
        let done: Vec<(ObjectId, Stream)> = candidates.par_iter().filter_map(|c| shrink(c, &s, cap).map(|st| (c.id, st))).collect();
        shrunk = done.len();
        for (id, st) in done {
            doc.objects.insert(id, Object::Stream(st));
        }
    }
    let merged = merge_duplicates(&mut doc);
    if s.strip {
        strip_hidden(&mut doc);
    }
    doc.prune_objects();
    doc.compress();
    if doc.version.as_str() < "1.5" {
        doc.version = "1.5".into();
    }
    let mut out = Vec::new();
    doc.save_with_options(&mut out, SaveOptions::builder().use_object_streams(true).use_xref_streams(true).compression_level(9).build())
        .map_err(|e| format!("Couldn't write the PDF: {e}"))?;
    let mut warnings: Vec<&str> = vec![];
    // Never hand back a file that doesn't open again.
    if Document::load_mem(&out).map(|d| d.get_pages().len()).ok() != Some(pages.len()) {
        out = b.to_vec();
        warnings.push("This PDF couldn't be rewritten safely, so the original was kept.");
    }
    let mut kept = false;
    if out.len() >= b.len() {
        out = b.to_vec();
        kept = true;
        warnings.push("This PDF is already well compressed. The original was kept.");
    }
    let info = json!({
        "kind": "pdf", "extension": "pdf", "keptOriginal": kept, "pages": pages.len(),
        "images": total, "imagesShrunk": shrunk, "duplicatesMerged": merged,
        "originalBytes": b.len(), "bytes": out.len(),
        "savings": ((1.0 - out.len() as f64 / b.len() as f64) * 1000.0).round() / 10.0,
        "quality": s.quality, "width": 0, "height": 0,
        "duration": started.elapsed().as_millis() as u64, "warnings": warnings,
    });
    Ok(Output { buffer: out, preview: None, screen: None, info })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::dictionary;

    /// A one-page PDF with real text and a large noisy photo, the way scanners and phones make them.
    fn sample(photo_px: u32) -> Vec<u8> {
        let mut doc = Document::with_version("1.4");
        let pages_id = doc.new_object_id();
        let font = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"});
        let mut rgb = Vec::with_capacity((photo_px * photo_px * 3) as usize);
        let mut seed = 7u32;
        for y in 0..photo_px {
            for x in 0..photo_px {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let n = (seed >> 24) as u8 / 8;
                rgb.extend([(x * 255 / photo_px) as u8 ^ n, (y * 255 / photo_px) as u8, 128u8.wrapping_add(n)]);
            }
        }
        let photo = jpeg(&rgb, 3, photo_px, photo_px, 98).unwrap();
        let img = doc.add_object(Stream::new(dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => photo_px as i64, "Height" => photo_px as i64, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode"}, photo));
        let content = Content { operations: vec![
            Operation::new("BT", vec![]), Operation::new("Tf", vec!["F1".into(), 24.into()]), Operation::new("Td", vec![72.into(), 720.into()]),
            Operation::new("Tj", vec![Object::string_literal("Hello, crisp text")]), Operation::new("ET", vec![]),
            Operation::new("q", vec![]), Operation::new("cm", vec![468.into(), 0.into(), 0.into(), 468.into(), 72.into(), 200.into()]),
            Operation::new("Do", vec!["Im1".into()]), Operation::new("Q", vec![]),
        ]};
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page = doc.add_object(dictionary! {"Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
            "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}, "XObject" => dictionary! {"Im1" => img}}});
        doc.objects.insert(pages_id, Object::Dictionary(dictionary! {"Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1, "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()]}));
        let catalog = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => pages_id});
        doc.trailer.set("Root", catalog);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    fn text_of(b: &[u8]) -> Vec<u8> {
        let doc = Document::load_mem(b).unwrap();
        let id = *doc.get_pages().values().next().unwrap();
        doc.get_page_content(id)
    }

    #[test]
    fn shrinks_photo_and_keeps_text() {
        let src = sample(2400);
        let out = compress(&src, &json!({"pdf": {"quality": 70, "maxPpi": 150}})).unwrap();
        assert!(out.buffer.len() * 2 < src.len(), "{} -> {}", src.len(), out.buffer.len());
        assert_eq!(text_of(&src), text_of(&out.buffer), "page content must be untouched");
        assert_eq!(out.info["imagesShrunk"], 1);
        let doc = Document::load_mem(&out.buffer).unwrap();
        let img = doc.objects.values().find(|o| is_image(o)).unwrap().as_stream().unwrap();
        assert_eq!(img.dict.get(b"Width").unwrap().as_i64().unwrap(), 1650); // 150 ppi across an 11-inch page
    }

    #[test]
    fn lossless_leaves_images_alone() {
        let src = sample(600);
        let out = compress(&src, &json!({"pdf": {"lossless": true}})).unwrap();
        assert_eq!(out.info["imagesShrunk"], 0);
        assert_eq!(text_of(&src), text_of(&out.buffer));
    }

    #[test]
    fn merges_duplicate_streams() {
        let mut doc = Document::load_mem(&sample(300)).unwrap();
        let img = doc.objects.values().find(|o| is_image(o)).unwrap().clone();
        doc.add_object(img);
        assert_eq!(merge_duplicates(&mut doc), 1);
    }

    #[test]
    fn refuses_locked_files() {
        let mut b = sample(100);
        b.extend_from_slice(b"\ntrailer << /Encrypt 9 0 R >>");
        assert!(compress(&b, &json!({})).is_err());
    }

    #[test]
    fn flat_graphics_stay_lossless() {
        let raw: Vec<u8> = (0..200 * 200).flat_map(|i| if i % 7 == 0 { [255, 0, 0] } else { [255, 255, 255] }).collect();
        assert!(few_colors(&raw, 3));
    }
}

#[cfg(test)]
mod bench {
    /// SQUEEZE_PDFS="a.pdf|b.pdf" SQUEEZE_OUT=dir cargo test --release pdf::bench -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_files() {
        let out_dir = std::env::var("SQUEEZE_OUT").unwrap();
        for (i, p) in std::env::var("SQUEEZE_PDFS").unwrap().split('|').enumerate() {
            let b = std::fs::read(p).unwrap();
            let t = std::time::Instant::now();
            match super::compress(&b, &serde_json::json!({"pdf": {"quality": 75, "maxPpi": 150}})) {
                Ok(o) => {
                    std::fs::write(format!("{out_dir}/out-{i}.pdf"), &o.buffer).unwrap();
                    println!("PDF {i} {:.1} MB -> {:.1} MB ({}%) images {}/{} merged {} in {} ms", b.len() as f64 / 1048576.0, o.buffer.len() as f64 / 1048576.0, o.info["savings"], o.info["imagesShrunk"], o.info["images"], o.info["duplicatesMerged"], t.elapsed().as_millis());
                }
                Err(e) => println!("PDF {i} error: {e}"),
            }
        }
    }
}
