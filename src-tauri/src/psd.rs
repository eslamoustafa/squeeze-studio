//! Photoshop files (PSD and PSB), made smaller without touching a single layer pixel.
//!
//! Only three changes, all of which Photoshop writes itself:
//! 1. Old "document ancestors" lists in the XMP metadata are removed. Copy-pasting between files
//!    makes this list grow, and it is a well-known cause of PSDs weighing tens of megabytes.
//! 2. Uncompressed channels are stored with RLE, Photoshop's own lossless compression.
//! 3. Optionally, the full-size composite preview is replaced by a blank one, exactly what
//!    "Maximize compatibility: Never" does. Photoshop rebuilds it from the layers; other apps lose the preview.
//!
//! Every other byte is copied as it is. The result is read back and compared with the original,
//! and if anything differs the original is kept.
use crate::engine::{png_fast, resize, Output, Pixels, R, MAX_PIXELS};
use serde_json::{json, Value};

pub fn is_psd(b: &[u8]) -> bool {
    b.len() > 26 && &b[..4] == b"8BPS" && matches!(u16::from_be_bytes([b[4], b[5]]), 1 | 2)
}

#[derive(Clone, Copy)]
pub struct Settings {
    pub history: bool,
    pub rle: bool,
    pub drop_composite: bool,
    pub zip: bool,
}

impl Settings {
    pub fn from(o: &Value) -> Settings {
        let p = &o["psd"];
        Settings {
            history: p["history"].as_bool().unwrap_or(true),
            rle: p["rle"].as_bool().unwrap_or(true),
            drop_composite: p["dropComposite"].as_bool().unwrap_or(false),
            zip: p["zip"].as_bool().unwrap_or(false),
        }
    }
}

// ---------- reading ----------

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.b.len()).ok_or("This Photoshop file is damaged or cut short.")?;
        let s = &self.b[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn u16(&mut self) -> R<u16> {
        self.take(2).map(|s| u16::from_be_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> R<u32> {
        self.take(4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn len(&mut self, big: bool) -> R<usize> {
        if big { self.take(8).map(|s| u64::from_be_bytes(s.try_into().unwrap()) as usize) } else { self.u32().map(|n| n as usize) }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Channel {
    id: i16,
    compression: u16,
    data: Vec<u8>, // as stored, without the compression word
}

#[derive(Clone, PartialEq, Debug)]
struct Layer {
    rect: [i32; 4], // top, left, bottom, right
    blend: Vec<u8>, // signature, key, opacity, clipping, flags, filler
    extra: Vec<u8>, // masks, blending ranges, name, tagged blocks
    channels: Vec<Channel>,
}

/// Part of the global tagged blocks after the layer info. 16- and 32-bit documents keep their
/// layers in an `Lr16` or `Lr32` block here; everything else is copied byte for byte.
#[derive(Clone, PartialEq)]
enum TailPart {
    Raw(Vec<u8>),
    Layers { head: Vec<u8>, long: bool, depth: u16, count: i16, layers: Vec<Layer> },
}

#[derive(Clone)]
struct Psd {
    big: bool,
    header: Vec<u8>,
    channels: u16,
    height: usize,
    width: usize,
    depth: u16,
    mode: u16,
    mode_data: Vec<u8>,
    resources: Vec<u8>,
    /// None when the layer-and-mask section is empty.
    layer_count: Option<i16>,
    layers: Vec<Layer>,
    /// Global mask and tagged blocks after the layer info.
    tail: Vec<TailPart>,
    composite_compression: u16,
    composite: Vec<u8>,
}

const DAMAGED: &str = "This Photoshop file is damaged or cut short.";

/// Layer records followed by their channel data, as in the layer info section and `Lr16`/`Lr32` blocks.
fn parse_records(b: &[u8], big: bool) -> R<(i16, Vec<Layer>)> {
    let mut r = Reader { b, pos: 0 };
    let count = r.u16()? as i16;
    let mut layers = vec![];
    let mut lens = vec![];
    for _ in 0..count.unsigned_abs() {
        let mut rect = [0i32; 4];
        for v in &mut rect {
            *v = r.u32()? as i32;
        }
        let nch = r.u16()? as usize;
        if nch > 56 {
            return Err("This Photoshop file has an unsupported layer.".into());
        }
        let mut chans = vec![];
        for _ in 0..nch {
            let id = r.u16()? as i16;
            chans.push((id, r.len(big)?));
        }
        let blend = r.take(12)?.to_vec();
        let n = r.u32()? as usize;
        let extra = r.take(n)?.to_vec();
        lens.push(chans.iter().map(|c| c.1).collect::<Vec<_>>());
        layers.push(Layer { rect, blend, extra, channels: chans.iter().map(|&(id, _)| Channel { id, compression: 0, data: vec![] }).collect() });
    }
    for (layer, lens) in layers.iter_mut().zip(lens) {
        for (ch, len) in layer.channels.iter_mut().zip(lens) {
            if len < 2 {
                // An empty channel stores nothing at all, not even a compression word.
                ch.compression = u16::MAX;
                r.take(len)?;
                continue;
            }
            ch.compression = r.u16()?;
            ch.data = r.take(len - 2)?.to_vec();
        }
    }
    Ok((count, layers))
}

fn write_records(count: i16, layers: &[Layer], big: bool) -> Vec<u8> {
    let mut info = (count as u16).to_be_bytes().to_vec();
    for l in layers {
        for v in l.rect {
            info.extend(v.to_be_bytes());
        }
        info.extend((l.channels.len() as u16).to_be_bytes());
        for c in &l.channels {
            info.extend(c.id.to_be_bytes());
            put_len(&mut info, if c.compression == u16::MAX { 0 } else { c.data.len() + 2 }, big);
        }
        info.extend(&l.blend);
        info.extend((l.extra.len() as u32).to_be_bytes());
        info.extend(&l.extra);
    }
    for l in layers {
        for c in l.channels.iter().filter(|c| c.compression != u16::MAX) {
            info.extend(c.compression.to_be_bytes());
            info.extend(&c.data);
        }
    }
    while info.len() % 4 != 0 {
        info.push(0);
    }
    info
}

/// Keys whose length is 8 bytes in a PSB (from Adobe's file format specification).
const LONG_KEYS: &[&[u8; 4]] = &[b"LMsk", b"Lr16", b"Lr32", b"Layr", b"Mt16", b"Mt32", b"Mtrn", b"Alph", b"FMsk", b"lnk2", b"FEid", b"FXid", b"PxSD"];

/// Splits the tail into its tagged blocks. Anything unexpected leaves the whole tail as one untouched part.
fn parse_tail(t: &[u8], big: bool) -> Vec<TailPart> {
    try_tail(t, big).unwrap_or_else(|| if t.is_empty() { vec![] } else { vec![TailPart::Raw(t.to_vec())] })
}

fn try_tail(t: &[u8], big: bool) -> Option<Vec<TailPart>> {
    let mask = u32::from_be_bytes(t.get(..4)?.try_into().ok()?) as usize;
    let mut pos = 4usize.checked_add(mask).filter(|&e| e <= t.len())?;
    let (mut parts, mut raw_start, mut after_layers) = (vec![], 0, false);
    while pos < t.len() {
        let start = [pos, (pos + 1) & !1, (pos + 3) & !3].into_iter().find(|&a| t.get(a..a + 4).is_some_and(|s| s == b"8BIM" || s == b"8B64"));
        let Some(s) = start else {
            if t[pos..].iter().all(|&x| x == 0) { break } else { return None }
        };
        if after_layers && t[raw_start..s].iter().all(|&x| x == 0) {
            raw_start = s; // padding of the block we rewrite: write_records pads on its own
        }
        after_layers = false;
        let key: [u8; 4] = t.get(s + 4..s + 8)?.try_into().ok()?;
        let long = big && LONG_KEYS.contains(&&key);
        let (n, data) = if long {
            (u64::from_be_bytes(t.get(s + 8..s + 16)?.try_into().ok()?) as usize, s + 16)
        } else {
            (u32::from_be_bytes(t.get(s + 8..s + 12)?.try_into().ok()?) as usize, s + 12)
        };
        let end = data.checked_add(n).filter(|&e| e <= t.len())?;
        if &key == b"Lr16" || &key == b"Lr32" {
            if raw_start < s {
                parts.push(TailPart::Raw(t[raw_start..s].to_vec()));
            }
            let (count, layers) = parse_records(&t[data..end], big).ok()?;
            parts.push(TailPart::Layers { head: t[s..s + 8].to_vec(), long, depth: if &key == b"Lr16" { 16 } else { 32 }, count, layers });
            raw_start = end;
            after_layers = true;
        }
        pos = end;
    }
    if raw_start < t.len() && !(after_layers && t[raw_start..].len() < 4 && t[raw_start..].iter().all(|&x| x == 0)) {
        parts.push(TailPart::Raw(t[raw_start..].to_vec()));
    }
    Some(parts)
}

fn parse(b: &[u8]) -> R<Psd> {
    if !is_psd(b) {
        return Err("This isn't a Photoshop file.".into());
    }
    let mut r = Reader { b, pos: 0 };
    let header = r.take(26)?.to_vec();
    let big = header[5] == 2;
    let be32 = |o: usize| u32::from_be_bytes([header[o], header[o + 1], header[o + 2], header[o + 3]]) as usize;
    let channels = u16::from_be_bytes([header[12], header[13]]);
    let (height, width) = (be32(14), be32(18));
    let depth = u16::from_be_bytes([header[22], header[23]]);
    let mode = u16::from_be_bytes([header[24], header[25]]);
    let n = r.u32()? as usize;
    let mode_data = r.take(n)?.to_vec();
    let n = r.u32()? as usize;
    let resources = r.take(n)?.to_vec();

    let section = r.len(big)?;
    let section_end = r.pos.checked_add(section).filter(|&e| e <= b.len()).ok_or(DAMAGED)?;
    let (mut layer_count, mut layers, mut tail) = (None, vec![], vec![]);
    if section > 0 {
        let info = r.len(big)?;
        if info > 0 {
            let (count, l) = parse_records(r.take(info)?, big)?;
            layer_count = Some(count);
            layers = l;
        }
        tail = parse_tail(r.take(section_end.checked_sub(r.pos).ok_or(DAMAGED)?)?, big);
    }
    r.pos = section_end;
    let composite_compression = r.u16()?;
    let composite = b[r.pos..].to_vec();
    Ok(Psd { big, header, channels, height, width, depth, mode, mode_data, resources, layer_count, layers, tail, composite_compression, composite })
}

// ---------- writing ----------

fn put_len(out: &mut Vec<u8>, n: usize, big: bool) {
    if big { out.extend((n as u64).to_be_bytes()) } else { out.extend((n as u32).to_be_bytes()) }
}

fn write(p: &Psd) -> Vec<u8> {
    let mut out = p.header.clone();
    out.extend((p.mode_data.len() as u32).to_be_bytes());
    out.extend(&p.mode_data);
    out.extend((p.resources.len() as u32).to_be_bytes());
    out.extend(&p.resources);
    // The section goes straight into `out`; its length is filled in afterwards, so no second copy.
    let at = out.len();
    put_len(&mut out, 0, p.big);
    let mut section = out;
    if let Some(count) = p.layer_count {
        let info = write_records(count, &p.layers, p.big);
        put_len(&mut section, info.len(), p.big);
        section.extend(info);
    } else if !p.tail.is_empty() {
        put_len(&mut section, 0, p.big);
    }
    for part in &p.tail {
        match part {
            TailPart::Raw(b) => section.extend(b),
            TailPart::Layers { head, long, count, layers, .. } => {
                let data = write_records(*count, layers, p.big);
                section.extend(head);
                put_len(&mut section, data.len(), *long);
                section.extend(data);
            }
        }
    }
    let mut out = section;
    let mut len = vec![];
    put_len(&mut len, out.len() - at - if p.big { 8 } else { 4 }, p.big);
    out[at..at + len.len()].copy_from_slice(&len);
    out.extend(p.composite_compression.to_be_bytes());
    out.extend(&p.composite);
    out
}

// ---------- RLE (PackBits) ----------

fn pack_row(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let mut run = 1;
        while i + run < row.len() && run < 128 && row[i + run] == row[i] {
            run += 1;
        }
        if run >= 2 {
            out.push((257 - run) as u8);
            out.push(row[i]);
            i += run;
        } else {
            let start = i;
            while i < row.len() && i - start < 128 && !(i + 1 < row.len() && row[i] == row[i + 1]) {
                i += 1;
            }
            out.push((i - start - 1) as u8);
            out.extend(&row[start..i]);
        }
    }
}

fn unpack_row(src: &[u8], len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(len);
    let mut i = 0;
    while out.len() < len && i < src.len() {
        let n = src[i] as i8;
        i += 1;
        if n >= 0 {
            let c = n as usize + 1;
            out.extend(src.get(i..i + c)?);
            i += c;
        } else if n != -128 {
            out.extend(std::iter::repeat_n(*src.get(i)?, 1 + (-(n as isize)) as usize));
            i += 1;
        }
    }
    (out.len() >= len).then(|| { out.truncate(len); out })
}

/// RLE data for `rows` rows of `row_len` bytes: the row byte counts, then the packed rows.
fn pack(raw: &[u8], rows: usize, row_len: usize, big: bool) -> Vec<u8> {
    let mut counts = Vec::with_capacity(rows * if big { 4 } else { 2 });
    let mut body = Vec::with_capacity(raw.len() / 2);
    for row in raw.chunks_exact(row_len.max(1)).take(rows) {
        let before = body.len();
        pack_row(row, &mut body);
        let n = body.len() - before;
        if big { counts.extend((n as u32).to_be_bytes()) } else { counts.extend((n as u16).to_be_bytes()) }
    }
    counts.extend(body);
    counts
}

fn unpack(data: &[u8], rows: usize, row_len: usize, big: bool) -> Option<Vec<u8>> {
    let w = if big { 4 } else { 2 };
    let mut pos = rows.checked_mul(w)?;
    let mut out = Vec::with_capacity(rows * row_len);
    for k in 0..rows {
        let c = data.get(k * w..k * w + w)?;
        let n = if big { u32::from_be_bytes(c.try_into().ok()?) as usize } else { u16::from_be_bytes(c.try_into().ok()?) as usize };
        out.extend(unpack_row(data.get(pos..pos + n)?, row_len)?);
        pos += n;
    }
    Some(out)
}

// ---------- ZIP with prediction (compression 3) ----------

/// Each row stores differences from the previous sample, then everything is deflated.
fn zip_predict(raw: &[u8], rows: usize, row_len: usize, depth: u16) -> Option<Vec<u8>> {
    use std::io::Write;
    let mut d = raw.get(..rows * row_len)?.to_vec();
    for row in d.chunks_exact_mut(row_len.max(1)) {
        if depth == 16 {
            for i in (1..row.len() / 2).rev() {
                let (a, b) = (u16::from_be_bytes([row[2 * i - 2], row[2 * i - 1]]), u16::from_be_bytes([row[2 * i], row[2 * i + 1]]));
                row[2 * i..2 * i + 2].copy_from_slice(&b.wrapping_sub(a).to_be_bytes());
            }
        } else {
            for i in (1..row.len()).rev() {
                row[i] = row[i].wrapping_sub(row[i - 1]);
            }
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    z.write_all(&d).ok()?;
    z.finish().ok()
}

fn unzip_predict(data: &[u8], rows: usize, row_len: usize, depth: u16) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut d = Vec::with_capacity(rows * row_len);
    flate2::read::ZlibDecoder::new(data).take((rows * row_len) as u64 + 1).read_to_end(&mut d).ok()?;
    if d.len() != rows * row_len {
        return None;
    }
    for row in d.chunks_exact_mut(row_len.max(1)) {
        if depth == 16 {
            for i in 1..row.len() / 2 {
                let (a, b) = (u16::from_be_bytes([row[2 * i - 2], row[2 * i - 1]]), u16::from_be_bytes([row[2 * i], row[2 * i + 1]]));
                row[2 * i..2 * i + 2].copy_from_slice(&b.wrapping_add(a).to_be_bytes());
            }
        } else {
            for i in 1..row.len() {
                row[i] = row[i].wrapping_add(row[i - 1]);
            }
        }
    }
    Some(d)
}

// ---------- the changes ----------

/// Removes every <photoshop:DocumentAncestors> element from the XMP resource (ID 1060).
fn clean_resources(res: &[u8]) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(res.len());
    let mut removed = 0;
    let mut i = 0;
    while i + 12 <= res.len() {
        let start = i;
        let id = u16::from_be_bytes([res[i + 4], res[i + 5]]);
        let name_len = res[i + 6] as usize;
        let name_end = i + 6 + ((name_len + 2) & !1);
        let Some(size) = res.get(name_end..name_end + 4).map(|s| u32::from_be_bytes(s.try_into().unwrap()) as usize) else { break };
        let data_start = name_end + 4;
        let data_end = data_start + size;
        if data_end > res.len() {
            break;
        }
        let next = (data_end + 1) & !1;
        if id == 1060 {
            let xml = String::from_utf8_lossy(&res[data_start..data_end]).into_owned();
            let (mut cleaned, mut n) = (xml, 0);
            loop {
                let (next_xml, k) = drop_ancestors(&cleaned);
                if k == 0 { break; }
                cleaned = next_xml;
                n += k;
            }
            if n > 0 {
                removed += n;
                out.extend(&res[start..name_end]);
                out.extend((cleaned.len() as u32).to_be_bytes());
                out.extend(cleaned.as_bytes());
                if cleaned.len() % 2 == 1 {
                    out.push(0);
                }
                i = next.min(res.len());
                continue;
            }
        }
        out.extend(&res[start..next.min(res.len())]);
        i = next.min(res.len());
    }
    out.extend(&res[i.min(res.len())..]);
    (out, removed)
}

/// Returns the XMP without the ancestors list and how many entries it held.
fn drop_ancestors(xml: &str) -> (String, usize) {
    const OPEN: &str = "<photoshop:DocumentAncestors";
    const CLOSE: &str = "</photoshop:DocumentAncestors>";
    let Some(a) = xml.find(OPEN) else { return (xml.to_string(), 0) };
    let after = &xml[a..];
    let gt = after.find('>').unwrap_or(0);
    let end = if after[..=gt].ends_with("/>") { a + gt + 1 } else if let Some(c) = after.find(CLOSE) { a + c + CLOSE.len() } else { return (xml.to_string(), 0) };
    let entries = xml[a..end].matches("<rdf:li").count().max(1);
    let mut out = String::with_capacity(xml.len());
    out.push_str(&xml[..a]);
    out.push_str(&xml[end..]);
    (out, entries)
}

fn row_len(width: usize, depth: u16) -> usize {
    (width * depth as usize).div_ceil(8)
}

fn dims(l: &Layer) -> (usize, usize) {
    ((l.rect[2] - l.rect[0]).max(0) as usize, (l.rect[3] - l.rect[1]).max(0) as usize)
}

/// Every group of layers in the file with its bit depth: the layer info section, then `Lr16`/`Lr32` blocks.
fn layer_groups(p: &Psd) -> Vec<(u16, &Vec<Layer>)> {
    let mut g = vec![(p.depth, &p.layers)];
    g.extend(p.tail.iter().filter_map(|t| match t { TailPart::Layers { depth, layers, .. } => Some((*depth, layers)), _ => None }));
    g
}

/// Every layer channel with what's needed to decode it, in file order.
fn channels(p: &Psd) -> Vec<(&Channel, usize, usize, u16)> {
    layer_groups(p).into_iter().flat_map(|(depth, layers)| layers.iter().flat_map(move |l| {
        let (h, w) = dims(l);
        l.channels.iter().map(move |c| (c, h, row_len(w, depth), depth))
    })).collect()
}

fn decoded(c: &Channel, h: usize, rl: usize, depth: u16, big: bool) -> Option<std::borrow::Cow<'_, [u8]>> {
    use std::borrow::Cow;
    match (c.id >= -1, c.compression) {
        (true, 0) => Some(Cow::Borrowed(&c.data[..])),
        (true, 1) => unpack(&c.data, h, rl, big).map(Cow::Owned),
        (true, 3) if depth != 32 => unzip_predict(&c.data, h, rl, depth).map(Cow::Owned),
        _ => Some(Cow::Borrowed(&c.data[..])), // masks, other ZIP: compared as stored, since we never change them
    }
}

/// True when every layer channel decodes to the same bytes: the proof that nothing changed.
/// Untouched channels are compared as stored; the rest are decoded in parallel, one pair at a time.
fn same_layer_pixels(a: &Psd, b: &Psd) -> bool {
    use rayon::prelude::*;
    let (x, y) = (channels(a), channels(b));
    x.len() == y.len() && x.par_iter().zip(y.par_iter()).with_max_len(1).all(|(&(c, h, rl, d), &(e, ..))| {
        (c.compression == e.compression && c.data == e.data) || decoded(c, h, rl, d, a.big) == decoded(e, h, rl, d, b.big)
    })
}

/// Everything except pixel data, which must come out identical.
fn structure(p: &Psd) -> Vec<Vec<u8>> {
    let mut v = vec![p.header.clone(), p.mode_data.clone()];
    for (_, layers) in layer_groups(p) {
        for l in layers {
            v.push([l.blend.clone(), l.extra.clone(), l.rect.iter().flat_map(|x| x.to_be_bytes()).collect(), l.channels.iter().flat_map(|c| c.id.to_be_bytes()).collect()].concat());
        }
    }
    for t in &p.tail {
        v.push(match t { TailPart::Raw(b) => b.clone(), TailPart::Layers { head, count, .. } => [head.clone(), count.to_be_bytes().to_vec()].concat() });
    }
    v
}

fn composite_pixels(p: &Psd) -> Option<Vec<u8>> {
    let rows = p.height * p.channels as usize;
    match p.composite_compression {
        0 => Some(p.composite.get(..rows * row_len(p.width, p.depth))?.to_vec()),
        1 => unpack(&p.composite, rows, row_len(p.width, p.depth), p.big),
        _ => None,
    }
}

fn has_layers(p: &Psd) -> bool {
    layer_groups(p).iter().any(|(_, l)| !l.is_empty())
        || p.tail.iter().any(|t| matches!(t, TailPart::Raw(b) if b.windows(8).any(|w| matches!(w, b"8BIMLr16" | b"8BIMLr32" | b"8B64Lr16" | b"8B64Lr32"))))
}

/// RLE for uncompressed channels; with `zip`, Photoshop's ZIP-with-prediction where it is smaller.
/// Channels are independent, so they are packed on every core: a 2 GB document has hundreds.
fn shrink_layers(layers: &mut [Layer], depth: u16, big: bool, s: Settings) -> (usize, usize) {
    use rayon::prelude::*;
    let mut jobs = vec![];
    for l in layers.iter_mut() {
        let (h, w) = dims(l);
        if h == 0 || w == 0 {
            continue;
        }
        jobs.extend(l.channels.iter_mut().filter(|c| c.id >= -1).map(|c| (c, h, row_len(w, depth))));
    }
    // Biggest first, so one huge channel doesn't start last and run alone.
    jobs.sort_by_key(|(c, ..)| std::cmp::Reverse(c.data.len()));
    jobs.into_par_iter().with_max_len(1).map(|(c, h, rl)| {
        let raw = match c.compression {
            0 if c.data.len() == h * rl => Some(std::borrow::Cow::Borrowed(&c.data[..])),
            1 if s.zip => unpack(&c.data, h, rl, big).map(std::borrow::Cow::Owned),
            _ => None,
        };
        let Some(raw) = raw else { return (0, 0) };
        if s.zip && depth != 32 {
            if let Some(z) = zip_predict(&raw, h, rl, depth).filter(|z| z.len() < c.data.len()) {
                c.data = z;
                c.compression = 3;
                return (0, 1);
            }
        }
        if s.rle && c.compression == 0 {
            let rle = pack(&raw, h, rl, big);
            if rle.len() < c.data.len() {
                c.data = rle;
                c.compression = 1;
                return (1, 0);
            }
        }
        (0, 0)
    }).reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
}

// ---------- preview ----------

/// The composite as straight RGBA, for previews and thumbnails. RGB, grayscale and CMYK at 8 or 16 bit.
pub fn composite_rgba(b: &[u8]) -> R<Pixels> {
    let p = parse(b)?;
    // Shrinking never decodes pixels, so a huge document is fine: its preview just skips pixels.
    let mut step = 1;
    while (p.width.div_ceil(step) * p.height.div_ceil(step)) as u64 > MAX_PIXELS {
        step += 1;
    }
    let (ow, oh) = (p.width.div_ceil(step), p.height.div_ceil(step));
    let color = match p.mode { 1 | 8 => 1, 3 => 3, 4 => 4, _ => return Err("This Photoshop color mode can't be previewed.".into()) };
    if !matches!(p.depth, 8 | 16) || (p.channels as usize) < color {
        return Err("This Photoshop color mode can't be previewed.".into());
    }
    let raw = composite_pixels(&p).ok_or("This Photoshop file has no readable preview.")?;
    let plane = p.width * p.height * (p.depth as usize / 8);
    let at = |c: usize, i: usize| raw[c * plane + i * (p.depth as usize / 8)];
    // A negative layer count means the first extra channel is the composite's transparency.
    let alpha = p.channels as usize > color && p.layer_count.is_some_and(|c| c < 0);
    let mut data = Vec::with_capacity(ow * oh * 4);
    for i in (0..p.height).step_by(step).flat_map(|y| (0..p.width).step_by(step).map(move |x| y * p.width + x)) {
        let a = if alpha { at(color, i) } else { 255 };
        match color {
            1 => { let g = at(0, i); data.extend([g, g, g, a]) }
            3 => data.extend([at(0, i), at(1, i), at(2, i), a]),
            _ => {
                // CMYK is stored as 255 minus ink; a plain conversion is enough for a preview.
                let k = at(3, i) as u32;
                data.extend([(at(0, i) as u32 * k / 255) as u8, (at(1, i) as u32 * k / 255) as u8, (at(2, i) as u32 * k / 255) as u8, a]);
            }
        }
    }
    Ok(Pixels { data, width: ow as u32, height: oh as u32 })
}

// ---------- compress ----------

pub fn compress(b: &[u8], o: &Value) -> R<Output> {
    let started = std::time::Instant::now();
    let s = Settings::from(o);
    let mut p = parse(b)?;
    let mut notes: Vec<String> = vec![];
    let mut warnings: Vec<&str> = vec![];

    if s.history {
        let (res, n) = clean_resources(&p.resources);
        if n > 0 {
            p.resources = res;
            notes.push(format!("Removed {n} old document references"));
        }
    }
    let (mut packed, mut zipped) = shrink_layers(&mut p.layers, p.depth, p.big, s);
    for t in &mut p.tail {
        if let TailPart::Layers { depth, layers, .. } = t {
            let (a, b) = shrink_layers(layers, *depth, p.big, s);
            packed += a;
            zipped += b;
        }
    }
    if s.rle && p.composite_compression == 0 {
        let rows = p.height * p.channels as usize;
        let rl = row_len(p.width, p.depth);
        if p.composite.len() >= rows * rl {
            let rle = pack(&p.composite[..rows * rl], rows, rl, p.big);
            if rle.len() < rows * rl {
                p.composite = rle;
                p.composite_compression = 1;
                packed += 1;
            }
        }
    }
    if packed > 0 {
        notes.push(format!("Compressed {packed} uncompressed channels"));
    }
    if zipped > 0 {
        notes.push(format!("Stronger compression for {zipped} layer channels"));
    }
    let mut dropped = false;
    if s.drop_composite {
        if !has_layers(&p) {
            warnings.push("This file has no layers, so its preview is the image itself and was kept.");
        } else if !matches!(p.mode, 1 | 3 | 4) || !matches!(p.depth, 8 | 16) {
            warnings.push("The preview was kept: this color mode isn't supported for that option.");
        } else {
            // White is the highest value in every channel, CMYK included (stored as 255 minus ink).
            let rows = p.height * p.channels as usize;
            let rl = row_len(p.width, p.depth);
            let mut blank_row = vec![];
            pack_row(&vec![0xFF; rl], &mut blank_row);
            let mut data = vec![];
            for _ in 0..rows {
                if p.big { data.extend((blank_row.len() as u32).to_be_bytes()) } else { data.extend((blank_row.len() as u16).to_be_bytes()) }
            }
            for _ in 0..rows {
                data.extend(&blank_row);
            }
            if data.len() < p.composite.len() {
                p.composite = data;
                p.composite_compression = 1;
                dropped = true;
                notes.push("Removed the full-size preview".into());
                warnings.push("Photoshop opens it as usual. Other apps and Explorer won't show a preview until it is saved again in Photoshop.");
            }
        }
    }

    let mut output = write(&p);
    let (width, height, big) = (p.width, p.height, p.big);
    drop(p); // A 2 GB document: hold as few copies at once as possible.
    // Proof: read both back and compare every pixel and every byte we didn't mean to change.
    let original = parse(b)?;
    let back = parse(&output)?;
    let same = structure(&back) == structure(&original)
        && same_layer_pixels(&back, &original)
        && (dropped || composite_pixels(&back) == composite_pixels(&original));
    drop((back, original));
    let mut kept = false;
    if !same || output.len() >= b.len() {
        if !same {
            warnings.push("The check after shrinking found a difference, so the original was kept.");
        }
        output = b.to_vec();
        kept = true;
        notes.clear();
    }
    // The preview comes from the original: identical pixels, and still there when the preview is removed.
    let screen = composite_rgba(b).ok().map(|px| {
        let (w, h) = (px.width, px.height);
        let s = (crate::engine::SCREEN as f64 / w.max(h) as f64).min(1.0);
        resize(&px, ((w as f64 * s) as u32).max(1), ((h as f64 * s) as u32).max(1), fast_image_resize::FilterType::Lanczos3).and_then(|p| png_fast(&p))
    }).transpose()?;
    let info = json!({
        "width": width, "height": height, "extension": if big { "psb" } else { "psd" }, "keptOriginal": kept,
        "originalBytes": b.len(), "bytes": output.len(), "savings": ((1.0 - output.len() as f64 / b.len() as f64) * 1000.0).round() / 10.0,
        "similarity": if dropped { Value::Null } else { json!(100.0) }, "notes": notes, "warnings": warnings,
        "duration": started.elapsed().as_millis() as u64,
    });
    Ok(Output { buffer: output, preview: None, screen, info })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A small layered RGB PSD: two raw layers, an XMP history list, a raw composite.
    pub fn sample(layers: bool) -> Vec<u8> {
        let (w, h) = (40u32, 30u32);
        let mut b = b"8BPS".to_vec();
        b.extend(1u16.to_be_bytes());
        b.extend([0; 6]);
        b.extend(3u16.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend(w.to_be_bytes());
        b.extend(8u16.to_be_bytes());
        b.extend(3u16.to_be_bytes());
        b.extend(0u32.to_be_bytes());
        let ancestors: String = (0..300).map(|i| format!("<rdf:li>xmp.did:{i:032x}</rdf:li>")).collect();
        let xmp = format!("<x:xmpmeta><rdf:Description><photoshop:DocumentAncestors><rdf:Bag>{ancestors}</rdf:Bag></photoshop:DocumentAncestors><xmp:CreatorTool>test</xmp:CreatorTool></rdf:Description></x:xmpmeta>");
        let mut res = b"8BIM".to_vec();
        res.extend(1060u16.to_be_bytes());
        res.extend([0, 0]);
        res.extend((xmp.len() as u32).to_be_bytes());
        res.extend(xmp.as_bytes());
        if xmp.len() % 2 == 1 { res.push(0); }
        res.extend(b"8BIM");
        res.extend(1005u16.to_be_bytes());
        res.extend([0, 0]);
        res.extend(16u32.to_be_bytes());
        res.extend([7; 16]);
        b.extend((res.len() as u32).to_be_bytes());
        b.extend(res);
        let mut section = vec![];
        if layers {
            let mut info = (-2i16).to_be_bytes().to_vec();
            let mut data = vec![];
            for (k, rect) in [[0i32, 0, 30, 40], [5, 10, 25, 30]].iter().enumerate() {
                for v in rect { info.extend(v.to_be_bytes()); }
                info.extend(4u16.to_be_bytes());
                let (lh, lw) = ((rect[2] - rect[0]) as usize, (rect[3] - rect[1]) as usize);
                for id in [-1i16, 0, 1, 2] {
                    info.extend(id.to_be_bytes());
                    info.extend(((lh * lw + 2) as u32).to_be_bytes());
                    data.extend(0u16.to_be_bytes());
                    data.extend((0..lh * lw).map(|i| if id == -1 { 255 } else { ((i / 7) as u8).wrapping_mul(k as u8 + 3) }));
                }
                info.extend(b"8BIMnorm");
                info.extend([255, 0, 8, 0]);
                let name = format!("Layer {k}");
                let mut extra = 0u32.to_be_bytes().to_vec();
                extra.extend(0u32.to_be_bytes());
                extra.push(name.len() as u8);
                extra.extend(name.as_bytes());
                while (extra.len() - 8) % 4 != 0 { extra.push(0); }
                info.extend((extra.len() as u32).to_be_bytes());
                info.extend(extra);
            }
            info.extend(data);
            while info.len() % 2 != 0 { info.push(0); }
            section.extend((info.len() as u32).to_be_bytes());
            section.extend(info);
            section.extend(0u32.to_be_bytes()); // global mask
        }
        b.extend((section.len() as u32).to_be_bytes());
        b.extend(section);
        b.extend(0u16.to_be_bytes());
        b.extend((0..3 * w * h).map(|i| (i % 251) as u8 / 4 * 4));
        b
    }

    #[test]
    fn packbits_round_trips() {
        for row in [vec![], vec![1], vec![1, 1], vec![1, 2, 3], (0..300).map(|i| (i / 5) as u8).collect::<Vec<_>>(), vec![9; 1000], (0..1000).map(|i| (i * 7 % 256) as u8).collect()] {
            let mut out = vec![];
            pack_row(&row, &mut out);
            assert_eq!(unpack_row(&out, row.len()).unwrap(), row);
        }
    }

    #[test]
    fn layered_psd_shrinks_and_keeps_every_pixel() {
        let src = sample(true);
        let out = compress(&src, &json!({})).unwrap();
        assert_eq!(out.info["keptOriginal"], false, "{}", out.info);
        assert!(out.buffer.len() < src.len() / 2, "{} -> {}", src.len(), out.buffer.len());
        let (a, b) = (parse(&src).unwrap(), parse(&out.buffer).unwrap());
        assert!(same_layer_pixels(&a, &b));
        assert_eq!(composite_pixels(&a), composite_pixels(&b));
        assert!(!String::from_utf8_lossy(&b.resources).contains("DocumentAncestors"));
        assert!(String::from_utf8_lossy(&b.resources).contains("CreatorTool"), "rest of XMP kept");
        assert!(b.layers.iter().all(|l| l.extra == a.layers[0].extra || l.extra == a.layers[1].extra));
        // Shrinking twice changes nothing more.
        let again = compress(&out.buffer, &json!({})).unwrap();
        assert_eq!(again.info["keptOriginal"], true);
        assert!(out.screen.is_some());
    }

    #[test]
    fn pixel_check_catches_one_changed_byte() {
        let src = sample(true);
        let zip = compress(&src, &json!({"psd": {"zip": true}})).unwrap();
        let (a, mut b) = (parse(&src).unwrap(), parse(&zip.buffer).unwrap());
        assert!(same_layer_pixels(&a, &b));
        let c = b.layers[0].channels.iter_mut().find(|c| c.compression == 3).unwrap();
        let mut raw = unzip_predict(&c.data, 30, 40, 8).unwrap();
        raw[123] ^= 1;
        c.data = zip_predict(&raw, 30, 40, 8).unwrap();
        assert!(!same_layer_pixels(&a, &b));
    }

    #[test]
    fn zip_is_smaller_and_lossless() {
        let src = sample(true);
        let rle = compress(&src, &json!({})).unwrap();
        let zip = compress(&src, &json!({"psd": {"zip": true}})).unwrap();
        assert!(zip.buffer.len() < rle.buffer.len(), "{} vs {}", zip.buffer.len(), rle.buffer.len());
        let (a, b) = (parse(&src).unwrap(), parse(&zip.buffer).unwrap());
        assert!(b.layers.iter().flat_map(|l| &l.channels).any(|c| c.compression == 3));
        assert!(same_layer_pixels(&a, &b));
        let row: Vec<u8> = (0..64u32).flat_map(|i| ((i * 997) as u16).to_be_bytes()).collect();
        assert_eq!(unzip_predict(&zip_predict(&row, 2, 64, 16).unwrap(), 2, 64, 16).unwrap(), row);
    }

    /// 16-bit documents keep their layers in an `Lr16` block after an empty layer info section.
    fn sample16() -> Vec<u8> {
        let (w, h) = (24usize, 16usize);
        let chan = |id: i16, k: u16| Channel { id, compression: 0, data: (0..w * h).flat_map(|i| ((i / 5) as u16 * k).to_be_bytes()).collect() };
        let layer = Layer { rect: [0, 0, h as i32, w as i32], blend: b"8BIMnorm\xff\0\x08\0".to_vec(), extra: vec![0; 12], channels: vec![chan(-1, 0), chan(0, 3), chan(1, 5), chan(2, 7)] };
        let records = write_records(1, &[layer], false);
        let mut b = b"8BPS\0\x01\0\0\0\0\0\0\0\x03".to_vec();
        b.extend((h as u32).to_be_bytes());
        b.extend((w as u32).to_be_bytes());
        b.extend([0, 16, 0, 3]);
        b.extend([0; 8]); // no mode data, no resources
        let mut section = 0u32.to_be_bytes().to_vec(); // empty layer info
        section.extend(0u32.to_be_bytes()); // global mask
        section.extend(b"8BIMLr16");
        section.extend((records.len() as u32).to_be_bytes());
        section.extend(records);
        b.extend((section.len() as u32).to_be_bytes());
        b.extend(section);
        b.extend(0u16.to_be_bytes());
        b.extend(vec![0x40; 3 * w * h * 2]);
        b
    }

    #[test]
    fn sixteen_bit_layers_shrink_too() {
        let src = sample16();
        let a = parse(&src).unwrap();
        assert!(matches!(a.tail.as_slice(), [TailPart::Raw(_), TailPart::Layers { depth: 16, count: 1, .. }]));
        let out = compress(&src, &json!({"psd": {"zip": true}})).unwrap();
        assert_eq!(out.info["keptOriginal"], false, "{}", out.info);
        assert!(out.buffer.len() < src.len() / 3, "{} -> {}", src.len(), out.buffer.len());
        let b = parse(&out.buffer).unwrap();
        assert!(same_layer_pixels(&a, &b));
        assert_eq!(structure(&a), structure(&b));
        assert_eq!(composite_pixels(&a), composite_pixels(&b));
    }

    #[test]
    fn preview_removal_only_with_layers() {
        let layered = compress(&sample(true), &json!({"psd": {"dropComposite": true}})).unwrap();
        let p = parse(&layered.buffer).unwrap();
        assert!(composite_pixels(&p).unwrap().iter().all(|&v| v == 255));
        assert!(layered.info["similarity"].is_null());
        let flat = compress(&sample(false), &json!({"psd": {"dropComposite": true}})).unwrap();
        assert_eq!(composite_pixels(&parse(&flat.buffer).unwrap()), composite_pixels(&parse(&sample(false)).unwrap()), "flattened image kept");
        assert!(flat.info["warnings"].to_string().contains("no layers"));
    }

    #[test]
    fn options_off_keep_the_original() {
        let src = sample(true);
        let out = compress(&src, &json!({"psd": {"history": false, "rle": false}})).unwrap();
        assert_eq!(out.buffer, src);
        assert!(compress(b"8BPS\0\x01 short", &json!({})).is_err());
        let m = crate::engine::inspect(&src).unwrap();
        assert_eq!((m["format"].as_str(), m["width"].as_u64()), (Some("psd"), Some(40)));
        assert!(m["thumbnail"].as_str().unwrap().starts_with("data:image/webp"));
        // Sent through the app's shared entry point, a PSD stays a PSD.
        assert_eq!(crate::compress_any(&src, &json!({"format": "webp"})).unwrap().info["extension"], "psd");
    }

    /// `SQUEEZE_PSD=file.psd cargo test psd_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn psd_real_file() {
        let path = std::env::var("SQUEEZE_PSD").unwrap();
        let b = std::fs::read(&path).unwrap();
        let t = std::time::Instant::now();
        let m = crate::engine::inspect(&b).unwrap();
        println!("inspect {:?} {}x{}", t.elapsed(), m["width"], m["height"]);
        let out = compress(&b, &json!({"psd": {"dropComposite": std::env::var("SQUEEZE_DROP").is_ok(), "zip": std::env::var("SQUEEZE_ZIP").is_ok()}})).unwrap();
        println!("PSD {} -> {} {}", b.len(), out.buffer.len(), out.info);
        if let Ok(dest) = std::env::var("SQUEEZE_OUT") {
            std::fs::write(dest, &out.buffer).unwrap();
        }
    }
}

