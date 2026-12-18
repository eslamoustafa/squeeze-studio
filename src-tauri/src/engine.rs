//! Decode, transform and encode images.
use base64::Engine as _;
use fast_image_resize as fir;
use serde_json::{json, Map, Value};
use std::io::Cursor;
use std::time::Instant;
use crate::meta;

pub const MAX_PIXELS: u64 = 100_000_000;
pub const MAX_DIM: u32 = 16_384;
pub const SCREEN: u32 = 2560;

pub type R<T> = Result<T, String>;
fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Straight (not premultiplied) 8-bit RGBA.
#[derive(Clone)]
pub struct Pixels {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub struct Decoded {
    pub px: Pixels,
    pub format: &'static str,
    pub has_alpha: bool,
    pub pages: u32,
    pub depth16: bool,
    pub has_profile: bool,
    pub exif: Option<Vec<u8>>,
}

// ---------- formats ----------

pub struct Format {
    pub id: &'static str,
    pub name: &'static str,
    pub ext: &'static str,
    pub description: &'static str,
    pub lossless: bool,
}

pub const FORMATS: &[Format] = &[
    Format { id: "webp", name: "WebP", ext: "webp", description: "Compact, versatile · recommended", lossless: true },
    Format { id: "jpeg", name: "MozJPEG", ext: "jpg", description: "Best compatibility for photos", lossless: false },
    Format { id: "avif", name: "AVIF", ext: "avif", description: "Small files · slower encoding", lossless: false },
    Format { id: "png", name: "OxiPNG", ext: "png", description: "Lossless PNG optimization", lossless: true },
    Format { id: "jpeg-native", name: "JPEG · fast", ext: "jpg", description: "Fast JPEG encoder", lossless: false },
    Format { id: "png-native", name: "PNG · fast", ext: "png", description: "Fast lossless PNG", lossless: true },
    Format { id: "bmp", name: "BMP", ext: "bmp", description: "Uncompressed bitmap · large files", lossless: false },
    Format { id: "jxl", name: "JPEG XL", ext: "jxl", description: "Smallest files · lossless JPEG repack · fewer apps open it", lossless: true },
    Format { id: "svg", name: "SVG", ext: "svg", description: "Optimize SVG files · stays vector", lossless: true },
];

fn default_options(id: &str) -> Value {
    match id {
        "webp" => json!({"method":4,"sns_strength":50,"filter_strength":60,"filter_sharpness":0,"filter_type":1,"partitions":0,"segments":4,"pass":1,"preprocessing":0,"autofilter":0,"alpha_compression":1,"alpha_filtering":1,"alpha_quality":100,"image_hint":0,"near_lossless":100,"use_sharp_yuv":0}),
        "jpeg" => json!({"progressive":true,"optimize_coding":true,"smoothing":0,"auto_subsample":true}),
        "avif" => json!({"speed":6}),
        "png" => json!({"level":2}),
        _ => json!({}),
    }
}

pub fn formats() -> Value {
    Value::Array(
        FORMATS
            .iter()
            .map(|f| {
                let mut o = json!({"id":f.id,"name":f.name,"ext":f.ext,"description":f.description,"options":default_options(f.id)});
                if f.lossless {
                    o["lossless"] = json!(true);
                }
                o
            })
            .collect(),
    )
}

// ---------- decoding ----------

fn sniff(b: &[u8]) -> &'static str {
    let at = |o: usize, s: &[u8]| b.len() >= o + s.len() && &b[o..o + s.len()] == s;
    if at(0, &[0xFF, 0xD8, 0xFF]) { "jpeg" }
    else if at(0, b"\x89PNG") { "png" }
    else if at(0, b"GIF8") { "gif" }
    else if at(0, b"RIFF") && at(8, b"WEBP") { "webp" }
    else if at(0, b"II*\0") || at(0, b"MM\0*") { "tiff" }
    else if at(0, b"BM") { "bmp" }
    else if at(4, b"ftyp") && (at(8, b"avif") || at(8, b"avis")) { "avif" }
    else if at(4, b"ftyp") && [b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1", b"msf1"].iter().any(|s| at(8, *s)) { "heic" }
    else if at(0, &[0xFF, 0x0A]) || at(4, b"JXL ") { "jxl" }
    else if crate::psd::is_psd(b) { "psd" }
    else if at(0, &[0xF4, 0xFF, 0x6F]) { "wp2" }
    else if at(0, b"II\xBC") { "jxr" }
    else if at(0, &[0, 0, 1, 0]) { "ico" }
    else if at(0, b"qoif") { "qoi" }
    else if at(0, b"#?RADIANCE") || at(0, b"#?RGBE") { "hdr" }
    else {
        let head = String::from_utf8_lossy(&b[..b.len().min(4096)]).to_ascii_lowercase();
        if head.contains("<svg") { "svg" } else { "unknown" }
    }
}

fn check_size(w: u32, h: u32) -> R<()> {
    let px = w as u64 * h as u64;
    if w == 0 || h == 0 || px > MAX_PIXELS {
        return Err(format!(
            "Image is {w} × {h} ({:.0} megapixels). The limit is {} megapixels.",
            px as f64 / 1e6,
            MAX_PIXELS / 1_000_000
        ));
    }
    Ok(())
}

/// Convert from an embedded ICC profile to sRGB so every encoder sees the same colours.
fn to_srgb(px: &mut Pixels, icc: &[u8]) {
    if let Some(input) = qcms::Profile::new_from_slice(icc, false) {
        let srgb = qcms::Profile::new_sRGB();
        if let Some(t) = qcms::Transform::new(&input, &srgb, qcms::DataType::RGBA8, qcms::Intent::Perceptual) {
            t.apply(&mut px.data);
        }
    }
}

pub fn decode(b: &[u8]) -> R<Decoded> {
    match sniff(b) {
        "wp2" => Err("WebP 2 images can't be opened.".into()),
        "svg" => decode_svg(b),
        "jxl" => decode_jxl(b),
        "avif" => decode_avif(b),
        "psd" => crate::psd::composite_rgba(b).map(|px| {
            let has_alpha = px.data.chunks_exact(4).any(|p| p[3] < 255);
            Decoded { px, format: "psd", has_alpha, pages: 1, depth16: false, has_profile: false, exif: None }
        }),
        "heic" => crate::wic::decode(b).map(|(px, has_alpha)| Decoded { px, format: "heic", has_alpha, pages: 1, depth16: false, has_profile: false, exif: None }),
        "jxr" => crate::wic::decode_as(b, "This JPEG XR image can't be opened.").map(|(px, has_alpha)| Decoded { px, format: "jxr", has_alpha, pages: 1, depth16: false, has_profile: false, exif: None }),
        // Camera RAW: TIFF-shaped ones (NEF, ARW, DNG, CR2) are told apart from real TIFFs by Windows' codec.
        "tiff" if !crate::wic::plain_tiff(b) => decode_camera(b),
        // Only extensions in VALID get here, so a file without a known signature is a RAW (CR3, RAF, ORF, RW2) or a TGA.
        "unknown" => decode_camera(b).or_else(|e| decode_raster(b, "tga").map_err(|_| e)),
        fmt => decode_raster(b, fmt),
    }
}

fn decode_camera(b: &[u8]) -> R<Decoded> {
    crate::wic::decode_as(b, crate::wic::NEEDS_RAW).map(|(px, has_alpha)| Decoded { px, format: "raw", has_alpha, pages: 1, depth16: false, has_profile: false, exif: None })
}

/// HDR (linear light, 1.0 = SDR white) to 8-bit sRGB. Extended Reinhard on the brightest channel keeps hues and
/// makes the 99.9th-percentile highlight white; content that is already SDR passes through unchanged.
pub fn tonemap(f: &[f32]) -> Vec<u8> {
    let peak = |p: &[f32]| p[0].max(p[1]).max(p[2]);
    let clean = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
    let step = (f.len() / 4 / 1_000_000).max(1);
    let mut sample: Vec<f32> = f.chunks_exact(4).step_by(step).map(|p| clean(peak(p))).collect();
    let lw = if sample.is_empty() { 1.0 } else {
        let k = (sample.len() - 1) * 999 / 1000;
        *sample.select_nth_unstable_by(k, f32::total_cmp).1
    }.max(1.0);
    let srgb = |c: f32| { let c = c.clamp(0.0, 1.0); (if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } * 255.0 + 0.5) as u8 };
    f.chunks_exact(4).flat_map(|p| {
        let m = clean(peak(p));
        // Scale so the peak channel m becomes m(1 + m/lw²)/(1 + m): identity when lw = 1, lw maps to 1.
        let s = if m > 0.0 && lw > 1.0 { (1.0 + m / (lw * lw)) / (1.0 + m) } else { 1.0 };
        [srgb(clean(p[0]) * s), srgb(clean(p[1]) * s), srgb(clean(p[2]) * s), (clean(p[3]).min(1.0) * 255.0 + 0.5) as u8]
    }).collect()
}

fn decode_raster(b: &[u8], fmt: &'static str) -> R<Decoded> {
    use image::ImageDecoder;
    let mut reader = image::ImageReader::new(Cursor::new(b));
    if fmt == "tga" { reader.set_format(image::ImageFormat::Tga) } else { reader = reader.with_guessed_format().map_err(err)? }
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(3 << 30);
    reader.limits(limits);
    let mut dec = reader.into_decoder().map_err(err)?;
    let (w, h) = dec.dimensions();
    check_size(w, h)?;
    let icc = dec.icc_profile().ok().flatten();
    let orientation = dec.orientation().ok();
    let ct = dec.color_type();
    let exif = dec.exif_metadata().ok().flatten();
    let mut img = image::DynamicImage::from_decoder(dec).map_err(err)?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    let pages = match fmt {
        "gif" => image::codecs::gif::GifDecoder::new(Cursor::new(b))
            .map(|d| image::AnimationDecoder::into_frames(d).take(2).count() as u32)
            .unwrap_or(1)
            .max(1),
        "webp" => image::codecs::webp::WebPDecoder::new(Cursor::new(b))
            .map(|d| if d.has_animation() { 2 } else { 1 })
            .unwrap_or(1),
        _ => 1,
    };
    let mut px = if matches!(img, image::DynamicImage::ImageRgb32F(_) | image::DynamicImage::ImageRgba32F(_)) {
        let f = img.to_rgba32f();
        Pixels { width: f.width(), height: f.height(), data: tonemap(f.as_raw()) }
    } else {
        let rgba = img.to_rgba8();
        Pixels { width: rgba.width(), height: rgba.height(), data: rgba.into_raw() }
    };
    if let Some(icc) = &icc {
        to_srgb(&mut px, icc);
    }
    Ok(Decoded {
        px,
        format: fmt,
        has_alpha: ct.has_alpha(),
        pages,
        depth16: ct.bytes_per_pixel() / ct.channel_count() as u8 > 1,
        has_profile: icc.is_some(),
        exif,
    })
}

fn svg_tree(b: &[u8]) -> R<resvg::usvg::Tree> {
    use resvg::usvg;
    // System fonts load once, on the first SVG that has text.
    static FONTS: std::sync::OnceLock<usvg::FontdbResolver> = std::sync::OnceLock::new();
    let resolvers = usvg::Resolvers { font: FONTS.get_or_init(usvg::FontdbResolver::system), ..Default::default() };
    usvg::Tree::from_data(b, &usvg::Options::default(), &resolvers).map_err(err)
}

fn decode_svg(b: &[u8]) -> R<Decoded> {
    use resvg::tiny_skia;
    let tree = svg_tree(b)?;
    let size = tree.size().to_int_size();
    check_size(size.width(), size.height())?;
    let mut pm = tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("SVG has no size.")?;
    resvg::render(&tree, tiny_skia::Transform::default(), &mut pm.as_mut());
    let data = pm.pixels().iter().flat_map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
    Ok(Decoded { px: Pixels { data, width: size.width(), height: size.height() }, format: "svg", has_alpha: true, pages: 1, depth16: false, has_profile: false, exif: None })
}

fn decode_jxl(b: &[u8]) -> R<Decoded> {
    use jxl_oxide::{EnumColourEncoding, JxlImage, RenderingIntent};
    let mut img = JxlImage::builder().read(Cursor::new(b)).map_err(err)?;
    check_size(img.width(), img.height())?;
    img.request_color_encoding(EnumColourEncoding::srgb(RenderingIntent::Relative));
    let render = img.render_frame(0).map_err(err)?;
    let mut stream = render.stream();
    let (w, h, ch) = (stream.width(), stream.height(), stream.channels() as usize);
    let mut buf = vec![0u8; w as usize * h as usize * ch];
    stream.write_to_buffer(&mut buf);
    let data = expand_channels(&buf, ch);
    Ok(Decoded { px: Pixels { data, width: w, height: h }, format: "jxl", has_alpha: ch == 2 || ch == 4, pages: (img.num_loaded_keyframes() as u32).max(1), depth16: false, has_profile: false, exif: None })
}

fn expand_channels(buf: &[u8], ch: usize) -> Vec<u8> {
    match ch {
        4 => buf.to_vec(),
        3 => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        2 => buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        _ => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
    }
}

fn decode_avif(b: &[u8]) -> R<Decoded> {
    let img = avif_decode::Decoder::from_avif(b).map_err(err)?.to_image().map_err(err)?;
    use avif_decode::Image;
    let (data, w, h) = match img {
        Image::Rgb8(i) => { let (w, h) = (i.width(), i.height()); (i.pixels().flat_map(|p| [p.r, p.g, p.b, 255]).collect(), w, h) }
        Image::Rgba8(i) => { let (w, h) = (i.width(), i.height()); (i.pixels().flat_map(|p| [p.r, p.g, p.b, p.a]).collect(), w, h) }
        Image::Rgb16(i) => { let (w, h) = (i.width(), i.height()); (i.pixels().flat_map(|p| [(p.r >> 8) as u8, (p.g >> 8) as u8, (p.b >> 8) as u8, 255]).collect(), w, h) }
        Image::Rgba16(i) => { let (w, h) = (i.width(), i.height()); (i.pixels().flat_map(|p| [(p.r >> 8) as u8, (p.g >> 8) as u8, (p.b >> 8) as u8, (p.a >> 8) as u8]).collect(), w, h) }
        Image::Gray8(i) => { let (w, h) = (i.width(), i.height()); (i.pixels().flat_map(|p| [p.value(), p.value(), p.value(), 255]).collect(), w, h) }
        Image::Gray16(i) => { let (w, h) = (i.width(), i.height()); (i.pixels().flat_map(|p| { let v = (p.value() >> 8) as u8; [v, v, v, 255] }).collect(), w, h) }
    };
    check_size(w as u32, h as u32)?;
    Ok(Decoded { px: Pixels { data, width: w as u32, height: h as u32 }, format: "avif", has_alpha: true, pages: 1, depth16: false, has_profile: false, exif: None })
}

// ---------- pixel operations ----------

pub fn resize(px: &Pixels, w: u32, h: u32, filter: fir::FilterType) -> R<Pixels> {
    if (w, h) == (px.width, px.height) {
        return Ok(px.clone());
    }
    let src = fir::images::Image::from_vec_u8(px.width, px.height, px.data.clone(), fir::PixelType::U8x4).map_err(err)?;
    let mut dst = fir::images::Image::new(w, h, fir::PixelType::U8x4);
    let opts = fir::ResizeOptions::new().resize_alg(fir::ResizeAlg::Convolution(filter));
    fir::Resizer::new().resize(&src, &mut dst, &opts).map_err(err)?;
    Ok(Pixels { data: dst.into_vec(), width: w, height: h })
}

fn fit_inside(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let s = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
    (((w as f64 * s).round() as u32).max(1), ((h as f64 * s).round() as u32).max(1))
}

fn kernel(name: &str) -> fir::FilterType {
    match name {
        "nearest" => fir::FilterType::Box,
        "cubic" => fir::FilterType::CatmullRom,
        "mitchell" => fir::FilterType::Mitchell,
        _ => fir::FilterType::Lanczos3, // lanczos2 has no exact match here; lanczos3 is the closest
    }
}

fn flatten(px: &mut Pixels, bg: [u8; 3]) {
    for p in px.data.chunks_exact_mut(4) {
        let a = p[3] as u32;
        for c in 0..3 {
            p[c] = ((p[c] as u32 * a + bg[c] as u32 * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
}

fn grayscale(px: &mut Pixels) {
    for p in px.data.chunks_exact_mut(4) {
        let y = (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32).round() as u8;
        p[0] = y;
        p[1] = y;
        p[2] = y;
    }
}

fn to_image(px: Pixels) -> image::RgbaImage {
    image::RgbaImage::from_raw(px.width, px.height, px.data).expect("pixel buffer size")
}
fn from_image(i: image::RgbaImage) -> Pixels {
    Pixels { width: i.width(), height: i.height(), data: i.into_raw() }
}

fn quantize(px: &Pixels, colors: u32, dither: f32) -> R<Pixels> {
    let mut attr = imagequant::new();
    attr.set_max_colors(colors.clamp(2, 256)).map_err(err)?;
    let rgba: Vec<imagequant::RGBA> = px.data.chunks_exact(4).map(|p| imagequant::RGBA::new(p[0], p[1], p[2], p[3])).collect();
    let mut img = attr.new_image(rgba.as_slice(), px.width as usize, px.height as usize, 0.0).map_err(err)?;
    let mut res = attr.quantize(&mut img).map_err(err)?;
    res.set_dithering_level(dither.clamp(0.0, 1.0)).map_err(err)?;
    let (palette, idx) = res.remapped(&mut img).map_err(err)?;
    let data = idx.iter().flat_map(|&i| { let c = palette[i as usize]; [c.r, c.g, c.b, c.a] }).collect();
    Ok(Pixels { data, width: px.width, height: px.height })
}

// ---------- encoders ----------

fn num(a: &Map<String, Value>, k: &str, d: f64) -> f64 {
    a.get(k).and_then(Value::as_f64).unwrap_or(d)
}
fn flag(a: &Map<String, Value>, k: &str, d: bool) -> bool {
    a.get(k).and_then(|v| v.as_bool().or_else(|| v.as_f64().map(|n| n != 0.0))).unwrap_or(d)
}

fn webp_config(q: u32, lossless: bool, a: &Map<String, Value>) -> R<webp::WebPConfig> {
    let mut c = webp::WebPConfig::new().map_err(|_| "WebP setup failed.")?;
    c.quality = q as f32;
    c.lossless = lossless as i32;
    c.exact = 1;
    c.method = num(a, "method", 4.0) as i32;
    c.sns_strength = num(a, "sns_strength", 50.0) as i32;
    c.filter_strength = num(a, "filter_strength", 60.0) as i32;
    c.filter_sharpness = num(a, "filter_sharpness", 0.0) as i32;
    c.filter_type = num(a, "filter_type", 1.0) as i32;
    c.partitions = num(a, "partitions", 0.0) as i32;
    c.segments = num(a, "segments", 4.0) as i32;
    c.pass = num(a, "pass", 1.0) as i32;
    c.preprocessing = num(a, "preprocessing", 0.0) as i32;
    c.autofilter = num(a, "autofilter", 0.0) as i32;
    c.alpha_compression = num(a, "alpha_compression", 1.0) as i32;
    c.alpha_filtering = num(a, "alpha_filtering", 1.0) as i32;
    c.alpha_quality = num(a, "alpha_quality", 100.0) as i32;
    c.image_hint = match num(a, "image_hint", 0.0) as u32 {
        1 => libwebp_sys::WebPImageHint::WEBP_HINT_PICTURE,
        2 => libwebp_sys::WebPImageHint::WEBP_HINT_PHOTO,
        3 => libwebp_sys::WebPImageHint::WEBP_HINT_GRAPH,
        _ => libwebp_sys::WebPImageHint::WEBP_HINT_DEFAULT,
    };
    c.near_lossless = if lossless { 100 } else { num(a, "near_lossless", 100.0) as i32 };
    c.use_sharp_yuv = num(a, "use_sharp_yuv", 0.0) as i32;
    c.thread_level = 1;
    Ok(c)
}

fn encode_webp(px: &Pixels, q: u32, lossless: bool, a: &Map<String, Value>) -> R<Vec<u8>> {
    let c = webp_config(q, lossless, a)?;
    let mem = webp::Encoder::from_rgba(&px.data, px.width, px.height)
        .encode_advanced(&c)
        .map_err(|e| format!("WebP encoding failed: {e:?}"))?;
    Ok(mem.to_vec())
}

fn encode_mozjpeg(px: &Pixels, q: u32, s444: bool, a: &Map<String, Value>) -> R<Vec<u8>> {
    let (w, h, data) = (px.width as usize, px.height as usize, &px.data);
    std::panic::catch_unwind(|| -> std::io::Result<Vec<u8>> {
        let mut c = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_EXT_RGBA);
        c.set_size(w, h);
        c.set_quality(q as f32);
        let full_chroma = s444 || (flag(a, "auto_subsample", true) && q >= 90);
        let s = if full_chroma { (1, 1) } else { (2, 2) };
        c.set_chroma_sampling_pixel_sizes(s, s);
        if flag(a, "progressive", true) {
            c.set_progressive_mode();
        }
        c.set_optimize_coding(flag(a, "optimize_coding", true));
        c.set_smoothing_factor(num(a, "smoothing", 0.0).clamp(0.0, 100.0) as u8);
        let mut c = c.start_compress(Vec::new())?;
        c.write_scanlines(data)?;
        c.finish()
    })
    .map_err(|_| "MozJPEG encoding failed.".to_string())?
    .map_err(err)
}

fn encode_avif(px: &Pixels, q: u32, a: &Map<String, Value>, exif: Option<&[u8]>) -> R<Vec<u8>> {
    let rgba: Vec<ravif::RGBA8> = px.data.chunks_exact(4).map(|p| ravif::RGBA8::new(p[0], p[1], p[2], p[3])).collect();
    let speed = num(a, "speed", 6.0).clamp(1.0, 10.0) as u8;
    let mut enc = ravif::Encoder::new();
    if let Some(e) = exif {
        enc = enc.with_exif(e.to_vec());
    }
    let out = enc
        .with_quality(q as f32)
        .with_alpha_quality(q as f32)
        .with_speed(speed)
        .encode_rgba(ravif::Img::new(rgba.as_slice(), px.width as usize, px.height as usize))
        .map_err(err)?;
    Ok(out.avif_file)
}

fn encode_jxl(px: &Pixels, q: u32, lossless: bool, exif: Option<&[u8]>) -> R<Vec<u8>> {
    use jpegxl_rs::encode::{EncoderFrame, Metadata};
    let runner = jpegxl_rs::parallel::threads_runner::ThreadsRunner::default();
    let alpha = px.data.chunks_exact(4).any(|p| p[3] < 255);
    let mut enc = jpegxl_rs::encoder_builder().parallel_runner(&runner).has_alpha(alpha).lossless(lossless).jpeg_quality(q as f32).build().map_err(err)?;
    if let Some(e) = exif {
        // The Exif box starts with a 4-byte offset to the TIFF header.
        let boxed: Vec<u8> = [0u8; 4].iter().chain(e).copied().collect();
        enc.add_metadata(&Metadata::Exif(&boxed), false);
    }
    if alpha {
        enc.encode_frame(&EncoderFrame::new(&px.data).num_channels(4), px.width, px.height).map_err(err)
    } else {
        let rgb: Vec<u8> = px.data.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        enc.encode_frame(&EncoderFrame::new(&rgb).num_channels(3), px.width, px.height).map_err(err)
    }
}

/// Repacks a JPEG into JPEG XL without decoding it: same pixels, and the JPEG can be rebuilt bit for bit.
fn repack_jpeg(b: &[u8], keep_meta: bool) -> R<Vec<u8>> {
    let src = if keep_meta { b.to_vec() } else { meta::strip_jpeg(b) };
    let runner = jpegxl_rs::parallel::threads_runner::ThreadsRunner::default();
    let mut enc = jpegxl_rs::encoder_builder().parallel_runner(&runner).use_container(true).uses_original_profile(true).build().map_err(err)?;
    enc.encode_jpeg(&src).map_err(err)
}

fn encode_png_fast(px: &Pixels) -> R<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(&mut out, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive)
        .write_image(&px.data, px.width, px.height, image::ExtendedColorType::Rgba8)
        .map_err(err)?;
    Ok(out)
}

fn encode_oxipng(px: &Pixels, level: u8) -> R<Vec<u8>> {
    use image::ImageEncoder;
    let mut raw = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(&mut raw, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::NoFilter)
        .write_image(&px.data, px.width, px.height, image::ExtendedColorType::Rgba8)
        .map_err(err)?;
    oxipng::optimize_from_memory(&raw, &oxipng::Options::from_preset(level.min(6))).map_err(err)
}

fn encode_jpeg_fast(px: &Pixels, q: u32, s444: bool, progressive: bool) -> R<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = jpeg_encoder::Encoder::new(&mut out, q.clamp(1, 100) as u8);
    e.set_sampling_factor(if s444 { jpeg_encoder::SamplingFactor::F_1_1 } else { jpeg_encoder::SamplingFactor::F_2_2 });
    e.set_progressive(progressive);
    e.encode(&px.data, px.width as u16, px.height as u16, jpeg_encoder::ColorType::Rgba).map_err(err)?;
    Ok(out)
}

fn encode_bmp(px: &Pixels) -> R<Vec<u8>> {
    let rgb: Vec<u8> = px.data.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = Vec::new();
    image::codecs::bmp::BmpEncoder::new(&mut out).encode(&rgb, px.width, px.height, image::ExtendedColorType::Rgb8).map_err(err)?;
    Ok(out)
}

pub fn png_fast(px: &Pixels) -> R<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(&mut out, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Adaptive)
        .write_image(&px.data, px.width, px.height, image::ExtendedColorType::Rgba8)
        .map_err(err)?;
    Ok(out)
}

/// A screen-sized PNG for huge images; None when the image already fits.
pub fn screen_of(px: &Pixels) -> R<Option<Vec<u8>>> {
    if px.width.max(px.height) <= SCREEN {
        return Ok(None);
    }
    let (w, h) = fit_inside(px.width, px.height, SCREEN, SCREEN);
    png_fast(&resize(px, w, h, fir::FilterType::Lanczos3)?).map(Some)
}

// ---------- public API ----------

pub fn inspect(b: &[u8]) -> R<Value> {
    let d = decode(b)?;
    let (tw, th) = fit_inside(d.px.width, d.px.height, 128, 96);
    let (tw, th) = if d.px.width <= 128 && d.px.height <= 96 { (d.px.width, d.px.height) } else { (tw, th) };
    let thumb = resize(&d.px, tw, th, fir::FilterType::Bilinear)?;
    let webp = webp::Encoder::from_rgba(&thumb.data, tw, th).encode(75.0);
    // A very large PSD is previewed smaller; report the document's real size.
    let be = |o: usize| u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let (width, height) = if d.format == "psd" { (be(18), be(14)) } else { (d.px.width, d.px.height) };
    Ok(json!({
        "width": width, "height": height, "format": d.format, "hasAlpha": d.has_alpha,
        "pages": d.pages, "depth": if d.depth16 { "ushort" } else { "uchar" }, "bytes": b.len(),
        "hasProfile": d.has_profile,
        "thumbnail": format!("data:image/webp;base64,{}", base64::engine::general_purpose::STANDARD.encode(&*webp)),
    }))
}

pub struct Output {
    pub buffer: Vec<u8>,
    pub preview: Option<Vec<u8>>,
    pub screen: Option<Vec<u8>>,
    pub info: Value,
}

fn checked_int(v: Option<&Value>, lo: i64, hi: i64, fallback: i64) -> i64 {
    v.and_then(Value::as_f64).map(|n| (n.round() as i64).clamp(lo, hi)).unwrap_or(fallback)
}

/// Mean SSIM over 8×8 luma blocks, both images composited over grey. 1.0 means identical.
pub fn similarity(a: &Pixels, b: &Pixels) -> f64 {
    if (a.width, a.height) != (b.width, b.height) || a.width < 8 || a.height < 8 {
        return 0.0;
    }
    let luma = |p: &[u8]| {
        let y = 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
        let al = p[3] as f64 / 255.0;
        y * al + 128.0 * (1.0 - al)
    };
    let (w, h) = (a.width as usize, a.height as usize);
    let (c1, c2) = ((0.01f64 * 255.0).powi(2), (0.03f64 * 255.0).powi(2));
    let (mut total, mut n) = (0.0, 0usize);
    for by in (0..=h - 8).step_by(8) {
        for bx in (0..=w - 8).step_by(8) {
            let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for y in by..by + 8 {
                for x in bx..bx + 8 {
                    let i = (y * w + x) * 4;
                    let (pa, pb) = (luma(&a.data[i..i + 4]), luma(&b.data[i..i + 4]));
                    sa += pa;
                    sb += pb;
                    saa += pa * pa;
                    sbb += pb * pb;
                    sab += pa * pb;
                }
            }
            let (ma, mb) = (sa / 64.0, sb / 64.0);
            let (va, vb, cov) = (saa / 64.0 - ma * ma, sbb / 64.0 - mb * mb, sab / 64.0 - ma * mb);
            total += ((2.0 * ma * mb + c1) * (2.0 * cov + c2)) / ((ma * ma + mb * mb + c1) * (va + vb + c2));
            n += 1;
        }
    }
    total / n as f64
}

fn trim(p: &Pixels) -> Pixels {
    let (w, h) = (p.width as usize, p.height as usize);
    let solid = |x: usize, y: usize| p.data[(y * w + x) * 4 + 3] != 0;
    let rows: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| solid(x, y))).collect();
    let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else { return p.clone() };
    let left = (0..w).find(|&x| (top..=bottom).any(|y| solid(x, y))).unwrap_or(0);
    let right = (0..w).rev().find(|&x| (top..=bottom).any(|y| solid(x, y))).unwrap_or(w - 1);
    let cw = right - left + 1;
    let data = (top..=bottom).flat_map(|y| p.data[(y * w + left) * 4..(y * w + left + cw) * 4].iter().copied()).collect();
    Pixels { data, width: cw as u32, height: (bottom - top + 1) as u32 }
}

fn hex_color(o: &Value) -> [u8; 3] {
    let hex = o["background"].as_str().unwrap_or("#ffffff");
    let bg = if hex.len() == 7 && hex.starts_with('#') { u32::from_str_radix(&hex[1..], 16).unwrap_or(0xffffff) } else { 0xffffff };
    [(bg >> 16) as u8, (bg >> 8) as u8, bg as u8]
}

/// Trim, resize, colour and orientation changes, in that order. Animation frames skip trim and palettes.
fn prepare(mut p: Pixels, o: &Value, format: &str, frame: bool) -> R<Pixels> {
    if o["trim"].as_bool().unwrap_or(false) && !frame {
        p = trim(&p);
    }
    let rz = &o["resize"];
    if rz["enabled"].as_bool().unwrap_or(false) {
        let w = rz["width"].as_f64().filter(|n| *n > 0.0);
        let h = rz["height"].as_f64().filter(|n| *n > 0.0);
        let bad = |n: Option<f64>| n.is_some_and(|n| n.fract() != 0.0 || n < 1.0 || n > MAX_DIM as f64);
        let area = w.unwrap_or(p.width as f64) * h.unwrap_or(p.height as f64);
        if bad(w) || bad(h) || area > MAX_PIXELS as f64 {
            return Err(format!("Resize dimensions exceed the {} megapixel / 16384 pixel dimension limit.", MAX_PIXELS / 1_000_000));
        }
        let enlarge = rz["enlarge"].as_bool().unwrap_or(false);
        let (tw, th) = match (w, h, rz["fit"].as_str()) {
            (Some(w), Some(h), Some("fill")) => {
                if !enlarge && (w as u32 > p.width || h as u32 > p.height) { (p.width, p.height) } else { (w as u32, h as u32) }
            }
            (None, None, _) => (p.width, p.height),
            _ => {
                let s = w.map_or(f64::MAX, |w| w / p.width as f64).min(h.map_or(f64::MAX, |h| h / p.height as f64));
                let s = if enlarge { s } else { s.min(1.0) };
                (((p.width as f64 * s).round() as u32).max(1), ((p.height as f64 * s).round() as u32).max(1))
            }
        };
        p = resize(&p, tw, th, kernel(rz["kernel"].as_str().unwrap_or("lanczos3")))?;
    }
    if o["grayscale"].as_bool().unwrap_or(false) {
        grayscale(&mut p);
    }
    if matches!(format, "jpeg" | "jpeg-native" | "bmp") || o["flatten"].as_bool().unwrap_or(false) {
        flatten(&mut p, hex_color(o));
    }
    let rotate = o["rotate"].as_i64().unwrap_or(0);
    let (flip, flop) = (o["flip"].as_bool().unwrap_or(false), o["flop"].as_bool().unwrap_or(false));
    if rotate != 0 || flip || flop {
        let mut i = to_image(p);
        i = match rotate { 90 => image::imageops::rotate90(&i), 180 => image::imageops::rotate180(&i), 270 => image::imageops::rotate270(&i), _ => i };
        if flip { image::imageops::flip_vertical_in_place(&mut i); }
        if flop { image::imageops::flip_horizontal_in_place(&mut i); }
        p = from_image(i);
    }
    if o["quantize"].as_bool().unwrap_or(false) && !frame {
        p = quantize(&p, checked_int(o.get("colors"), 2, 256, 256) as u32, o["dither"].as_f64().unwrap_or(1.0) as f32)?;
    }
    Ok(p)
}

/// Every frame of an animated GIF or WebP, fully composited, with its delay in milliseconds.
fn frames(b: &[u8], fmt: &str) -> R<Vec<(Pixels, i32)>> {
    use image::AnimationDecoder;
    let list = match fmt {
        "gif" => image::codecs::gif::GifDecoder::new(Cursor::new(b)).map_err(err)?.into_frames().collect_frames().map_err(err)?,
        "webp" => image::codecs::webp::WebPDecoder::new(Cursor::new(b)).map_err(err)?.into_frames().collect_frames().map_err(err)?,
        _ => return Err("Only GIF and WebP animations can be kept.".into()),
    };
    let area: u64 = list.iter().map(|f| f.buffer().width() as u64 * f.buffer().height() as u64).sum();
    if area > 4 * MAX_PIXELS {
        return Err("This animation is too large to keep. Enable First frame only.".into());
    }
    // Browsers play very short GIF delays at 100 ms.
    Ok(list.into_iter().map(|f| { let (n, d) = f.delay().numer_denom_ms(); let ms = if d == 0 { 0 } else { n / d }; (from_image(f.into_buffer()), if ms <= 10 { 100 } else { ms as i32 }) }).collect())
}

fn encode_animation(list: &[(Pixels, i32)], q: u32, lossless: bool, a: &Map<String, Value>) -> R<Vec<u8>> {
    let c = webp_config(q, lossless, a)?;
    let (w, h) = (list[0].0.width, list[0].0.height);
    let mut enc = webp::AnimEncoder::new(w, h, &c);
    enc.set_loop_count(0);
    let mut t = 0;
    for (p, ms) in list {
        enc.add_frame(webp::AnimFrame::from_rgba(&p.data, p.width, p.height, t));
        t += ms;
    }
    Ok(enc.try_encode().map_err(|e| format!("Animated WebP encoding failed: {e:?}"))?.to_vec())
}

/// Smaller, normalised SVG markup; vectors stay vectors.
fn optimize_svg(b: &[u8]) -> R<Vec<u8>> {
    use resvg::usvg;
    let tree = svg_tree(b)?;
    let opt = usvg::WriteOptions { indent: usvg::Indent::None, attributes_indent: usvg::Indent::None, ..Default::default() };
    Ok(tree.to_string(&opt).into_bytes())
}

fn size_info(b: &[u8], output: &[u8]) -> Value {
    json!({"originalBytes": b.len(), "bytes": output.len(), "savings": ((1.0 - output.len() as f64 / b.len() as f64) * 1000.0).round() / 10.0})
}

pub fn compress(b: &[u8], o: &Value) -> R<Output> {
    let started = Instant::now();
    let format = o["format"].as_str().unwrap_or("webp");
    let f = FORMATS.iter().find(|f| f.id == format).ok_or("Unsupported output format.")?;
    let lossless = o["lossless"].as_bool().unwrap_or(false);
    let quantize_on = o["quantize"].as_bool().unwrap_or(false);
    let gray = o["grayscale"].as_bool().unwrap_or(false);
    let target_kb = o["targetKB"].as_f64().filter(|n| *n > 0.0);
    let target_sim = o["targetSimilarity"].as_f64().filter(|n| *n > 0.0 && *n < 1.0).filter(|_| target_kb.is_none());
    let is_png = matches!(format, "png" | "png-native");
    let metadata = o["metadata"].as_str().unwrap_or("strip");

    if format == "svg" {
        if sniff(b) != "svg" {
            return Err("SVG output needs an SVG file. Choose another format for this image.".into());
        }
        let mut output = optimize_svg(b)?;
        let kept = output.len() >= b.len();
        if kept { output = b.to_vec(); }
        let d = decode(b)?;
        let mut info = size_info(b, &output);
        for (k, v) in [("width", json!(d.px.width)), ("height", json!(d.px.height)), ("extension", json!("svg")), ("keptOriginal", json!(kept)), ("similarity", json!(100.0)), ("warnings", json!([])), ("duration", json!(started.elapsed().as_millis() as u64))] {
            info[k] = v;
        }
        return Ok(Output { buffer: output, preview: None, screen: None, info });
    }

    let d = decode(b)?;
    let animated = d.pages > 1 && !o["firstFrame"].as_bool().unwrap_or(false);
    if animated && format != "webp" {
        return Err("Animated image: choose WebP to keep the animation, or enable First frame only.".into());
    }
    if lossless && !f.lossless {
        return Err("This format does not support lossless mode. Choose WebP or PNG.".into());
    }
    if lossless && (quantize_on || gray) {
        return Err("Color reduction and grayscale are incompatible with lossless mode.".into());
    }
    let edited = o["resize"]["enabled"].as_bool().unwrap_or(false) || o["rotate"].as_i64().unwrap_or(0) != 0 || ["flip", "flop", "quantize", "grayscale", "trim", "flatten"].iter().any(|k| o[*k].as_bool().unwrap_or(false));
    let repack = format == "jxl" && lossless && d.format == "jpeg" && !edited;
    if lossless && (d.depth16 || d.has_profile) && !is_png && !repack {
        return Err("Use PNG for lossless export of 16 bit or color-profile images.".into());
    }
    if (target_kb.is_some() || target_sim.is_some()) && (lossless || is_png || format == "bmp") {
        return Err("Target file size requires a lossy format.".into());
    }
    let empty = Map::new();
    let a = o["advanced"].as_object().unwrap_or(&empty);
    let mut quality = checked_int(o.get("quality"), 1, 100, 82) as u32;

    if animated {
        let list = frames(b, d.format)?.into_iter().map(|(p, ms)| prepare(p, o, format, true).map(|p| (p, ms))).collect::<R<Vec<_>>>()?;
        let output = encode_animation(&list, quality, lossless, a)?;
        let first = &list[0].0;
        let mut info = size_info(b, &output);
        let warnings: Vec<&str> = if output.len() > b.len() { vec!["Output is larger than the original. Try a lower quality."] } else { vec![] };
        for (k, v) in [("width", json!(first.width)), ("height", json!(first.height)), ("extension", json!("webp")), ("quality", json!(quality)), ("keptOriginal", json!(false)), ("frames", json!(list.len())), ("warnings", json!(warnings)), ("duration", json!(started.elapsed().as_millis() as u64))] {
            info[k] = v;
        }
        return Ok(Output { buffer: output, preview: None, screen: None, info });
    }

    let p = prepare(d.px.clone(), o, format, false)?;
    let exif = match (metadata, &d.exif) {
        ("keep" | "nogps", Some(e)) => meta::clean(e, metadata == "nogps"),
        _ => None,
    };
    let s444 = o["subsampling"].as_str() == Some("444");
    let encode = |q: u32| -> R<Vec<u8>> {
        let out = match format {
            "webp" => encode_webp(&p, q, lossless, a),
            "jpeg" => encode_mozjpeg(&p, q, s444, a),
            "avif" => encode_avif(&p, q, a, exif.as_deref()),
            "png" => encode_oxipng(&p, checked_int(a.get("level"), 0, 6, 2) as u8),
            "png-native" => encode_png_fast(&p),
            "jpeg-native" => encode_jpeg_fast(&p, q, s444, o["progressive"].as_bool().unwrap_or(false)),
            "bmp" => encode_bmp(&p),
            "jxl" if repack => repack_jpeg(b, metadata != "strip"),
            "jxl" => encode_jxl(&p, q, lossless, exif.as_deref()),
            _ => Err("Unsupported output format.".into()),
        }?;
        Ok(match &exif {
            Some(_) if format == "jxl" => out,
            Some(e) => meta::embed(f.ext, out, e, p.width, p.height, d.has_alpha),
            None => out,
        })
    };
    let sim_of = |buf: &[u8]| decode(buf).map(|x| similarity(&p, &x.px));
    let mut output;
    let mut similarity_score = None;
    if let Some(kb) = target_kb {
        let target = (kb * 1024.0) as usize;
        let (mut low, mut high) = (1u32, 100u32);
        let mut best: Option<(Vec<u8>, u32)> = None;
        let mut min: Option<(Vec<u8>, u32)> = None;
        for _ in 0..7 {
            if low > high { break; }
            let q = (low + high) / 2;
            let buf = encode(q)?;
            if min.as_ref().map_or(true, |m| buf.len() < m.0.len()) { min = Some((buf.clone(), q)); }
            if buf.len() <= target {
                if best.as_ref().map_or(true, |bst| q > bst.1) { best = Some((buf, q)); }
                low = q + 1;
            } else {
                if q == 0 { break; }
                high = q - 1;
            }
        }
        let (buf, q) = best.or(min).expect("at least one round ran");
        output = buf;
        quality = q;
    } else if let Some(goal) = target_sim {
        // Lowest quality that still looks the same: search 30–100.
        let (mut low, mut high) = (30u32, 100u32);
        let mut best: Option<(Vec<u8>, u32, f64)> = None;
        while low <= high {
            let q = (low + high) / 2;
            let buf = encode(q)?;
            let s = sim_of(&buf)?;
            if s >= goal {
                best = Some((buf, q, s));
                if q == 0 { break; }
                high = q - 1;
            } else {
                low = q + 1;
            }
        }
        let (buf, q, s) = match best { Some(b) => b, None => { let buf = encode(100)?; let s = sim_of(&buf)?; (buf, 100, s) } };
        output = buf;
        quality = q;
        similarity_score = Some(s);
    } else {
        output = encode(quality)?;
    }

    let resized = o["resize"]["enabled"].as_bool().unwrap_or(false);
    let rotate = o["rotate"].as_i64().unwrap_or(0);
    let untouched = !resized && rotate == 0 && !o["flip"].as_bool().unwrap_or(false) && !o["flop"].as_bool().unwrap_or(false) && !quantize_on && !gray && !o["trim"].as_bool().unwrap_or(false) && !o["flatten"].as_bool().unwrap_or(false) && d.pages == 1;
    let mut kept_original = false;
    // 16 bit or colour-managed PNGs keep their exact original bytes in lossless PNG mode.
    if is_png && lossless && (d.depth16 || d.has_profile) {
        if !untouched { return Err("For exact 16 bit/profile PNG preservation, disable transforms.".into()); }
        if d.format != "png" { return Err("Exact high bit depth/profile export currently requires a PNG input.".into()); }
        output = b.to_vec();
    }
    if is_png && d.format == "png" && untouched {
        if format == "png" && !d.has_profile && !d.depth16 {
            let level = checked_int(a.get("level"), 0, 6, 2) as u8;
            let mut opts = oxipng::Options::from_preset(level);
            if metadata == "strip" {
                opts.strip = oxipng::StripChunks::Safe;
            }
            if let Ok(candidate) = oxipng::optimize_from_memory(b, &opts) {
                if candidate.len() < output.len() { output = candidate; }
            }
        }
        if output.len() >= b.len() { output = b.to_vec(); kept_original = true; }
    }

    // The window shows these formats as they are; the screen copy needs the real decoded output.
    let lossless_out = lossless || is_png || format == "bmp";
    let shown = if lossless_out { None } else { Some(decode(&output)?.px) };
    let similarity_score = if lossless_out && !quantize_on { 1.0 } else { similarity_score.unwrap_or_else(|| shown.as_ref().map_or(1.0, |s| similarity(&p, s))) };
    let screen = if p.width.max(p.height) > SCREEN {
        screen_of(shown.as_ref().unwrap_or(&p))?
    } else if format == "jxl" {
        // The window can't show JPEG XL, so it gets a PNG of the result.
        Some(png_fast(shown.as_ref().unwrap_or(&p))?)
    } else {
        None
    };
    let larger = output.len() > b.len();
    let mut warnings = Vec::<&str>::new();
    if d.pages > 1 { warnings.push("First frame exported; animation removed."); }
    if (matches!(format, "jpeg" | "jpeg-native" | "bmp") || o["flatten"].as_bool().unwrap_or(false)) && d.has_alpha { warnings.push("Transparency flattened onto the selected background."); }
    if metadata != "strip" && exif.is_some() && matches!(format, "bmp" | "png-native" | "jpeg-native") { warnings.push("This format can't carry camera data, so it was removed."); }
    if larger { warnings.push(if f.ext == "png" { "PNG is larger than the source. Choose WebP for a smaller file." } else { "Output is larger than the original. Try a different format or quality." }); }
    let mut info = size_info(b, &output);
    for (k, v) in [
        ("width", json!(p.width)), ("height", json!(p.height)), ("extension", json!(f.ext)), ("quality", json!(quality)), ("keptOriginal", json!(kept_original)),
        ("targetMet", json!(target_kb.map(|kb| output.len() as f64 <= kb * 1024.0))),
        ("similarity", json!((similarity_score * 1000.0).floor() / 10.0)),
        ("metadataKept", json!(exif.is_some() && !matches!(format, "bmp" | "png-native" | "jpeg-native"))),
        ("duration", json!(started.elapsed().as_millis() as u64)), ("warnings", json!(warnings)),
    ] {
        info[k] = v;
    }
    Ok(Output { buffer: output, preview: None, screen, info })
}

/// Screen-sized copy of an original, decoded once.
pub fn screen_preview(b: &[u8]) -> R<Option<Vec<u8>>> {
    screen_of(&decode(b)?.px)
}
/// A PNG of an original the window can't show directly (SVG, TIFF, GIF, JPEG XL).
pub fn full_preview(b: &[u8]) -> R<Vec<u8>> {
    png_fast(&decode(b)?.px)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(w: u32, h: u32) -> Pixels {
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let a = if x < 8 { 0 } else { 255 };
                data.extend([(x * 255 / w) as u8, (y * 255 / h) as u8, ((x ^ y) & 255) as u8, a]);
            }
        }
        Pixels { data, width: w, height: h }
    }
    fn png(p: &Pixels) -> Vec<u8> { png_fast(p).unwrap() }
    fn run(src: &[u8], o: Value) -> Output { compress(src, &o).unwrap() }

    #[test]
    fn tonemap_keeps_sdr_and_tames_hdr() {
        let sdr = [0.5f32, 0.25, 1.0, 1.0];
        assert_eq!(tonemap(&sdr), [188, 137, 255, 255], "SDR is only gamma-encoded");
        let hdr: Vec<f32> = (0..1000).flat_map(|i| { let v = i as f32 / 100.0; [v, v * 0.5, 0.0, 1.0] }).collect();
        let out = tonemap(&hdr);
        assert!(out[999 * 4] >= 250 && out[999 * 4 + 1] < out[999 * 4], "peak white, hue kept");
        assert!(out[500 * 4] < 250, "highlights below the peak are not clipped");
    }

    #[test]
    fn every_format_encodes_and_decodes_back() {
        let src = png(&photo(320, 200));
        for f in ["webp", "jpeg", "avif", "png", "jpeg-native", "png-native", "bmp"] {
            let out = run(&src, json!({"format": f, "quality": 80}));
            let back = decode(&out.buffer).unwrap_or_else(|e| panic!("{f}: {e}"));
            assert_eq!((back.px.width, back.px.height), (320, 200), "{f}");
            assert_eq!(out.info["extension"], FORMATS.iter().find(|x| x.id == f).unwrap().ext);
        }
    }

    #[test]
    fn lossless_webp_and_png_keep_every_pixel() {
        let p = photo(64, 48);
        let src = png(&p);
        for f in ["webp", "png"] {
            let out = run(&src, json!({"format": f, "lossless": true}));
            assert!(decode(&out.buffer).unwrap().px.data == p.data, "{f} changed pixels");
        }
    }

    #[test]
    fn resize_fits_inside_and_never_enlarges() {
        let src = png(&photo(400, 200));
        let out = run(&src, json!({"format": "webp", "resize": {"enabled": true, "width": 100, "fit": "inside"}}));
        assert_eq!((out.info["width"].as_u64(), out.info["height"].as_u64()), (Some(100), Some(50)));
        let same = run(&src, json!({"format": "webp", "resize": {"enabled": true, "width": 1000}}));
        assert_eq!(same.info["width"], 400);
    }

    #[test]
    fn target_size_is_met_when_possible() {
        let src = png(&photo(512, 512));
        let out = run(&src, json!({"format": "webp", "targetKB": 8}));
        assert_eq!(out.info["targetMet"], true);
        assert!(out.buffer.len() <= 8 * 1024);
    }

    #[test]
    fn rules_match_the_interface() {
        let src = png(&photo(32, 32));
        assert!(compress(&src, &json!({"format": "jpeg", "lossless": true})).is_err());
        assert!(compress(&src, &json!({"format": "png", "targetKB": 5})).is_err());
        assert!(compress(&src, &json!({"format": "nope"})).is_err());
        let rotated = run(&src, json!({"format": "webp", "rotate": 90, "resize": {"enabled": true, "width": 32, "height": 16, "fit": "fill"}}));
        assert_eq!((rotated.info["width"].as_u64(), rotated.info["height"].as_u64()), (Some(16), Some(32)));
    }

    #[test]
    fn jpeg_flattens_transparency_and_warns() {
        let out = run(&png(&photo(32, 32)), json!({"format": "jpeg", "background": "#ff0000"}));
        let px = decode(&out.buffer).unwrap().px;
        assert!(px.data[0] > 200 && px.data[1] < 60, "transparent corner should be red");
        assert!(out.info["warnings"].to_string().contains("flattened"));
    }

    #[test]
    fn quantized_png_is_smaller_and_inspect_reports_metadata() {
        let src = png(&photo(200, 200));
        let full = run(&src, json!({"format": "png"}));
        let q = run(&src, json!({"format": "png", "quantize": true, "colors": 16, "dither": 0}));
        assert!(q.buffer.len() < full.buffer.len());
        let m = inspect(&src).unwrap();
        assert_eq!(m["width"], 200);
        assert_eq!(m["format"], "png");
        assert!(m["thumbnail"].as_str().unwrap().starts_with("data:image/webp;base64,"));
    }

    #[test]
    fn huge_images_get_a_screen_copy_and_limits_hold() {
        let src = png(&photo(3000, 100));
        let out = run(&src, json!({"format": "webp"}));
        let s = decode(&out.screen.unwrap()).unwrap().px;
        assert_eq!(s.width, SCREEN);
        assert!(check_size(20_000, 6_000).is_err());
    }

    fn jpeg_with_exif() -> Vec<u8> {
        let plain = run(&png(&photo(64, 48)), json!({"format": "jpeg", "quality": 95})).buffer;
        meta::embed("jpg", plain, &crate::meta::tests::sample(), 64, 48, false)
    }

    #[test]
    fn metadata_is_stripped_by_default_and_kept_on_request() {
        use image::ImageDecoder;
        let exif_of = |b: &[u8]| image::ImageReader::new(Cursor::new(b)).with_guessed_format().unwrap().into_decoder().unwrap().exif_metadata().unwrap();
        let src = jpeg_with_exif();
        assert!(decode(&src).unwrap().exif.is_some(), "source carries EXIF");
        for f in ["jpeg", "webp", "png"] {
            let stripped = run(&src, json!({"format": f}));
            assert!(exif_of(&stripped.buffer).is_none(), "{f} strips by default");
            let kept = run(&src, json!({"format": f, "metadata": "keep"}));
            let e = exif_of(&kept.buffer).unwrap_or_else(|| panic!("{f} keeps EXIF"));
            assert_eq!(kept.info["metadataKept"], true);
            assert!(e.windows(4).any(|w| w == [30, 0, 0, 0]), "{f} keeps GPS");
            let nogps = exif_of(&run(&src, json!({"format": f, "metadata": "nogps"})).buffer).unwrap();
            assert!(!nogps.windows(4).any(|w| w == [30, 0, 0, 0]), "{f} drops GPS");
            // The source says "rotate 90°": pixels are turned once and the copy says "upright", so no double turn.
            assert_eq!(decode(&kept.buffer).unwrap().px.width, 48, "{f} turned exactly once");
        }
        let avif = run(&src, json!({"format": "avif", "metadata": "keep"}));
        assert!(decode(&avif.buffer).is_ok());
    }

    #[test]
    fn similarity_tracks_quality_and_finds_the_lowest_safe_setting() {
        let p = photo(256, 256);
        assert!((similarity(&p, &p) - 1.0).abs() < 1e-9);
        let src = png(&p);
        let low = run(&src, json!({"format": "jpeg", "quality": 10}));
        let high = run(&src, json!({"format": "jpeg", "quality": 95}));
        assert!(low.info["similarity"].as_f64() < high.info["similarity"].as_f64());
        assert_eq!(run(&src, json!({"format": "png"})).info["similarity"], 100.0);
        let auto = run(&src, json!({"format": "webp", "targetSimilarity": 0.95}));
        assert!(auto.info["similarity"].as_f64().unwrap() >= 95.0);
        assert!(auto.info["quality"].as_u64().unwrap() < 100);
    }

    #[test]
    fn trim_and_flatten() {
        let mut p = Pixels { data: vec![0; 20 * 10 * 4], width: 20, height: 10 };
        for y in 2..5 { for x in 3..9 { p.data[(y * 20 + x) * 4..][..4].copy_from_slice(&[255, 0, 0, 255]); } }
        let out = run(&png(&p), json!({"format": "png", "trim": true}));
        assert_eq!((out.info["width"].as_u64(), out.info["height"].as_u64()), (Some(6), Some(3)));
        let flat = run(&png(&p), json!({"format": "png", "flatten": true, "background": "#00ff00"}));
        assert_eq!(&decode(&flat.buffer).unwrap().px.data[..4], &[0, 255, 0, 255]);
    }

    #[test]
    fn animated_gif_becomes_animated_webp() {
        let mut gif = Vec::new();
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut gif);
            for c in [0u8, 120, 240] {
                let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([c, 0, 0, 255]));
                enc.encode_frame(image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(50, 1))).unwrap();
            }
        }
        assert!(compress(&gif, &json!({"format": "jpeg"})).is_err());
        let out = run(&gif, json!({"format": "webp", "quality": 90}));
        assert_eq!(out.info["frames"], 3);
        assert!(decode(&out.buffer).unwrap().pages > 1, "output is animated");
        let still = run(&gif, json!({"format": "webp", "firstFrame": true}));
        assert_eq!(decode(&still.buffer).unwrap().pages, 1);
    }

    #[test]
    fn jpeg_xl_encodes_and_repacks_jpeg_losslessly() {
        let src = png(&photo(96, 64));
        let lossy = run(&src, json!({"format": "jxl", "quality": 80}));
        assert_eq!(decode(&lossy.buffer).unwrap().px.width, 96);
        assert!(lossy.screen.is_some(), "the window gets a PNG copy");
        let exact = run(&src, json!({"format": "jxl", "lossless": true}));
        assert!(decode(&exact.buffer).unwrap().px.data == photo(96, 64).data);
        let jpg = run(&src, json!({"format": "jpeg", "quality": 90})).buffer;
        let repacked = run(&jpg, json!({"format": "jxl", "lossless": true}));
        assert!(repacked.buffer.len() < jpg.len(), "{} vs {}", repacked.buffer.len(), jpg.len());
        // The JPEG comes back bit for bit, which is what "lossless repack" promises.
        let (_, back) = jpegxl_rs::decoder_builder().build().unwrap().reconstruct(&repacked.buffer).unwrap();
        assert!(matches!(back, jpegxl_rs::decode::Data::Jpeg(j) if j == meta::strip_jpeg(&jpg)));
        let with_exif = jpeg_with_exif();
        assert!(decode(&meta::strip_jpeg(&with_exif)).unwrap().exif.is_none());
        assert!(decode(&run(&with_exif, json!({"format": "jxl", "quality": 80, "metadata": "keep"})).buffer).is_ok());
    }

    #[test]
    fn svg_output_stays_vector() {
        let svg = br##"<?xml version="1.0"?>
<!-- a long comment that an optimizer should drop ............................................... -->
<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">   <metadata>made by hand</metadata>
    <rect width="40" height="20" fill="#00aa00"/>
</svg>"##;
        let out = run(svg, json!({"format": "svg"}));
        assert!(out.buffer.len() < svg.len());
        assert!(String::from_utf8_lossy(&out.buffer).contains("<svg"));
        assert_eq!(decode(&out.buffer).unwrap().px.data[1], 170);
        assert!(compress(&png(&photo(8, 8)), &json!({"format": "svg"})).is_err());
    }

    /// `SQUEEZE_HEIC=photo.heic cargo test heic -- --ignored` on a PC with HEIF Image Extensions.
    #[test]
    #[ignore]
    fn heic_decodes_through_windows() {
        let b = std::fs::read(std::env::var("SQUEEZE_HEIC").unwrap()).unwrap();
        let d = decode(&b).unwrap();
        println!("HEIC {} x {} alpha {}", d.px.width, d.px.height, d.has_alpha);
        assert_eq!(d.format, "heic");
        assert!(run(&b, json!({"format": "webp"})).buffer.len() > 100);
    }

    #[test]
    fn svg_renders() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#0a0"/></svg>"##;
        let d = decode(svg).unwrap();
        assert_eq!((d.px.width, d.px.height, d.px.data[1]), (40, 20, 170));
    }
}

#[cfg(test)]
mod bench {
    /// `SQUEEZE_BENCH=photo.jpg cargo test --release bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench() {
        let b = std::fs::read(std::env::var("SQUEEZE_BENCH").unwrap()).unwrap();
        for f in ["webp", "jpeg", "avif", "png"] {
            let t = std::time::Instant::now();
            let out = super::compress(&b, &serde_json::json!({"format": f, "quality": 82})).unwrap();
            println!("BENCH {f} {} ms {} bytes", t.elapsed().as_millis(), out.buffer.len());
        }
        for f in ["webp", "jpeg", "avif"] {
            for q in [40, 60, 75, 82, 90, 95] {
                let out = super::compress(&b, &serde_json::json!({"format": f, "quality": q})).unwrap();
                println!("SIM {f} q{q} {}% {} bytes", out.info["similarity"], out.buffer.len());
            }
            let t = std::time::Instant::now();
            let out = super::compress(&b, &serde_json::json!({"format": f, "targetSimilarity": 0.99})).unwrap();
            println!("AUTO {f} q{} {}% {} bytes {} ms", out.info["quality"], out.info["similarity"], out.buffer.len(), t.elapsed().as_millis());
        }
    }
}
