//! Decode, transform and encode images.
use base64::Engine as _;
use fast_image_resize as fir;
use serde_json::{json, Map, Value};
use std::io::Cursor;
use std::time::Instant;

pub const MAX_PIXELS: u64 = 100_000_000;
pub const MAX_DIM: u32 = 16_384;
pub const MAX_FILE: usize = 150 * 1024 * 1024;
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
    else if at(0, &[0xFF, 0x0A]) || at(4, b"JXL ") { "jxl" }
    else if at(0, &[0xF4, 0xFF, 0x6F]) { "wp2" }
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
    if b.len() > MAX_FILE {
        return Err("Image file is too large (150 MB maximum).".into());
    }
    match sniff(b) {
        "wp2" => Err("WebP 2 images can't be opened.".into()),
        "unknown" => Err("This file isn't a supported image.".into()),
        "svg" => decode_svg(b),
        "jxl" => decode_jxl(b),
        "avif" => decode_avif(b),
        fmt => decode_raster(b, fmt),
    }
}

fn decode_raster(b: &[u8], fmt: &'static str) -> R<Decoded> {
    use image::ImageDecoder;
    let mut reader = image::ImageReader::new(Cursor::new(b)).with_guessed_format().map_err(err)?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(3 << 30);
    reader.limits(limits);
    let mut dec = reader.into_decoder().map_err(err)?;
    let (w, h) = dec.dimensions();
    check_size(w, h)?;
    let icc = dec.icc_profile().ok().flatten();
    let orientation = dec.orientation().ok();
    let ct = dec.color_type();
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
    let rgba = img.to_rgba8();
    let mut px = Pixels { width: rgba.width(), height: rgba.height(), data: rgba.into_raw() };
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
    })
}

fn decode_svg(b: &[u8]) -> R<Decoded> {
    use resvg::{tiny_skia, usvg};
    // System fonts load once, on the first SVG that has text.
    static FONTS: std::sync::OnceLock<usvg::FontdbResolver> = std::sync::OnceLock::new();
    let resolvers = usvg::Resolvers { font: FONTS.get_or_init(usvg::FontdbResolver::system), ..Default::default() };
    let tree = usvg::Tree::from_data(b, &usvg::Options::default(), &resolvers).map_err(err)?;
    let size = tree.size().to_int_size();
    check_size(size.width(), size.height())?;
    let mut pm = tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("SVG has no size.")?;
    resvg::render(&tree, tiny_skia::Transform::default(), &mut pm.as_mut());
    let data = pm.pixels().iter().flat_map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
    Ok(Decoded { px: Pixels { data, width: size.width(), height: size.height() }, format: "svg", has_alpha: true, pages: 1, depth16: false, has_profile: false })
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
    Ok(Decoded { px: Pixels { data, width: w, height: h }, format: "jxl", has_alpha: ch == 2 || ch == 4, pages: (img.num_loaded_keyframes() as u32).max(1), depth16: false, has_profile: false })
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
    Ok(Decoded { px: Pixels { data, width: w as u32, height: h as u32 }, format: "avif", has_alpha: true, pages: 1, depth16: false, has_profile: false })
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

fn encode_webp(px: &Pixels, q: u32, lossless: bool, a: &Map<String, Value>) -> R<Vec<u8>> {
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

fn encode_avif(px: &Pixels, q: u32, a: &Map<String, Value>) -> R<Vec<u8>> {
    let rgba: Vec<ravif::RGBA8> = px.data.chunks_exact(4).map(|p| ravif::RGBA8::new(p[0], p[1], p[2], p[3])).collect();
    let speed = num(a, "speed", 6.0).clamp(1.0, 10.0) as u8;
    let out = ravif::Encoder::new()
        .with_quality(q as f32)
        .with_alpha_quality(q as f32)
        .with_speed(speed)
        .encode_rgba(ravif::Img::new(rgba.as_slice(), px.width as usize, px.height as usize))
        .map_err(err)?;
    Ok(out.avif_file)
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
    Ok(json!({
        "width": d.px.width, "height": d.px.height, "format": d.format, "hasAlpha": d.has_alpha,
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

pub fn compress(b: &[u8], o: &Value) -> R<Output> {
    let started = Instant::now();
    let format = o["format"].as_str().unwrap_or("webp");
    let f = FORMATS.iter().find(|f| f.id == format).ok_or("Unsupported output format.")?;
    let lossless = o["lossless"].as_bool().unwrap_or(false);
    let quantize_on = o["quantize"].as_bool().unwrap_or(false);
    let gray = o["grayscale"].as_bool().unwrap_or(false);
    let target_kb = o["targetKB"].as_f64().filter(|n| *n > 0.0);
    let is_png = matches!(format, "png" | "png-native");

    let d = decode(b)?;
    if d.pages > 1 && !o["firstFrame"].as_bool().unwrap_or(false) {
        return Err("Animated image: enable First frame only to export a still image.".into());
    }
    if lossless && !f.lossless {
        return Err("This format does not support lossless mode. Choose WebP or PNG.".into());
    }
    if lossless && (quantize_on || gray) {
        return Err("Color reduction and grayscale are incompatible with lossless mode.".into());
    }
    if lossless && (d.depth16 || d.has_profile) && !is_png {
        return Err("Use PNG for lossless export of 16 bit or color-profile images.".into());
    }
    if target_kb.is_some() && (lossless || is_png || format == "bmp") {
        return Err("Target file size requires a lossy format.".into());
    }

    let mut p = d.px.clone();
    let rz = &o["resize"];
    let resized = rz["enabled"].as_bool().unwrap_or(false);
    if resized {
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
    if gray {
        grayscale(&mut p);
    }
    if matches!(format, "jpeg" | "jpeg-native" | "bmp") {
        let hex = o["background"].as_str().unwrap_or("#ffffff");
        let bg = if hex.len() == 7 && hex.starts_with('#') { u32::from_str_radix(&hex[1..], 16).unwrap_or(0xffffff) } else { 0xffffff };
        flatten(&mut p, [(bg >> 16) as u8, (bg >> 8) as u8, bg as u8]);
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
    if quantize_on {
        p = quantize(&p, checked_int(o.get("colors"), 2, 256, 256) as u32, o["dither"].as_f64().unwrap_or(1.0) as f32)?;
    }

    let empty = Map::new();
    let a = o["advanced"].as_object().unwrap_or(&empty);
    let s444 = o["subsampling"].as_str() == Some("444");
    let encode = |q: u32| -> R<Vec<u8>> {
        match format {
            "webp" => encode_webp(&p, q, lossless, a),
            "jpeg" => encode_mozjpeg(&p, q, s444, a),
            "avif" => encode_avif(&p, q, a),
            "png" => encode_oxipng(&p, checked_int(a.get("level"), 0, 6, 2) as u8),
            "png-native" => encode_png_fast(&p),
            "jpeg-native" => encode_jpeg_fast(&p, q, s444, o["progressive"].as_bool().unwrap_or(false)),
            "bmp" => encode_bmp(&p),
            _ => Err("Unsupported output format.".into()),
        }
    };
    let mut quality = checked_int(o.get("quality"), 1, 100, 82) as u32;
    let mut output = encode(quality)?;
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
    }

    let untouched = !resized && rotate == 0 && !flip && !flop && !quantize_on && !gray && d.pages == 1;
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
            if let Ok(candidate) = oxipng::optimize_from_memory(b, &oxipng::Options::from_preset(level)) {
                if candidate.len() < output.len() { output = candidate; }
            }
        }
        if output.len() >= b.len() { output = b.to_vec(); kept_original = true; }
    }

    // The window shows these formats as they are; the screen copy needs the real decoded output.
    let lossless_out = lossless || is_png || format == "bmp";
    let screen = if p.width.max(p.height) > SCREEN {
        let shown = if lossless_out { p.clone() } else { decode(&output)?.px };
        screen_of(&shown)?
    } else { None };
    let larger = output.len() > b.len();
    let mut warnings = Vec::<&str>::new();
    if d.pages > 1 { warnings.push("First frame exported; animation removed."); }
    if matches!(format, "jpeg" | "jpeg-native" | "bmp") && d.has_alpha { warnings.push("Transparency flattened onto the selected background."); }
    if larger { warnings.push(if f.ext == "png" { "PNG is larger than the source. Choose WebP for a smaller file." } else { "Output is larger than the original. Try a different format or quality." }); }
    let info = json!({
        "width": p.width, "height": p.height, "extension": f.ext, "quality": quality, "keptOriginal": kept_original,
        "originalBytes": b.len(), "bytes": output.len(),
        "savings": ((1.0 - output.len() as f64 / b.len() as f64) * 1000.0).round() / 10.0,
        "targetMet": target_kb.map(|kb| output.len() as f64 <= kb * 1024.0),
        "duration": started.elapsed().as_millis() as u64, "warnings": warnings,
    });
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
    }
}
