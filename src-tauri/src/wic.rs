//! HEIC/HEIF through Windows' own codecs (WIC), so no HEVC decoder ships in the app.
use crate::engine::{Pixels, R, MAX_PIXELS};
use windows::core::w;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

const NEEDS_CODEC: &str = "HEIC needs the free HEIF Image Extensions from the Microsoft Store.";

pub fn decode(b: &[u8]) -> R<(Pixels, bool)> {
    unsafe {
        // Already initialised in another mode is fine: WIC works in either.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let stream = factory.CreateStream().map_err(|e| e.to_string())?;
        stream.InitializeFromMemory(b).map_err(|e| e.to_string())?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).map_err(|_| NEEDS_CODEC.to_string())?;
        let frame = decoder.GetFrame(0).map_err(|_| NEEDS_CODEC.to_string())?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).map_err(|e| e.to_string())?;
        if w == 0 || h == 0 || w as u64 * h as u64 > MAX_PIXELS {
            return Err(format!("Image is {w} × {h}. The limit is {} megapixels.", MAX_PIXELS / 1_000_000));
        }
        let rgba = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &frame).map_err(|_| NEEDS_CODEC.to_string())?;
        let mut data = vec![0u8; w as usize * h as usize * 4];
        rgba.CopyPixels(std::ptr::null(), w * 4, &mut data).map_err(|_| NEEDS_CODEC.to_string())?;
        let mut px = Pixels { data, width: w, height: h };
        if let Some(o) = orientation(&frame) {
            px = orient(px, o);
        }
        let alpha = px.data.chunks_exact(4).any(|p| p[3] < 255);
        Ok((px, alpha))
    }
}

unsafe fn orientation(frame: &IWICBitmapFrameDecode) -> Option<u16> {
    let reader = frame.GetMetadataQueryReader().ok()?;
    let mut v = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::default();
    reader.GetMetadataByName(w!("System.Photo.Orientation"), &mut v).ok()?;
    let inner = &v.Anonymous.Anonymous;
    (inner.vt == windows::Win32::System::Variant::VT_UI2).then(|| inner.Anonymous.uiVal)
}

/// EXIF orientation values 2–8 applied to the pixels.
fn orient(px: Pixels, o: u16) -> Pixels {
    use image::imageops::*;
    let i = image::RgbaImage::from_raw(px.width, px.height, px.data).expect("pixel buffer size");
    let i = match o {
        2 => flip_horizontal(&i),
        3 => rotate180(&i),
        4 => flip_vertical(&i),
        5 => flip_horizontal(&rotate90(&i)),
        6 => rotate90(&i),
        7 => flip_horizontal(&rotate270(&i)),
        8 => rotate270(&i),
        _ => i,
    };
    Pixels { width: i.width(), height: i.height(), data: i.into_raw() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a HEIC with Windows' own encoder, then reads it back through `decode`.
    #[test]
    fn heic_round_trip() {
        let path = std::env::temp_dir().join(format!("squeeze-{}.heic", std::process::id()));
        let (w, h) = (64u32, 40u32);
        let bgra: Vec<u8> = (0..w * h).flat_map(|i| [0, (i % w * 4) as u8, 200, 255]).collect();
        let written = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let Ok(enc) = f.CreateEncoder(&GUID_ContainerFormatHeif, std::ptr::null()) else {
                eprintln!("no HEIF encoder on this PC; skipping");
                return;
            };
            let stream = f.CreateStream().unwrap();
            stream.InitializeFromFilename(&windows::core::HSTRING::from(path.as_os_str()), 0x4000_0000).unwrap();
            enc.Initialize(&stream, WICBitmapEncoderNoCache).unwrap();
            let (mut frame, mut bag) = (None, None);
            enc.CreateNewFrame(&mut frame, &mut bag).unwrap();
            let frame = frame.unwrap();
            frame.Initialize(bag.as_ref()).unwrap();
            frame.SetSize(w, h).unwrap();
            let mut pf = GUID_WICPixelFormat32bppBGRA;
            frame.SetPixelFormat(&mut pf).unwrap();
            frame.WritePixels(h, w * 4, &bgra).unwrap();
            frame.Commit().unwrap();
            enc.Commit().unwrap();
            drop(stream);
            std::fs::read(&path).unwrap()
        };
        let _ = std::fs::remove_file(&path);
        assert_eq!(&written[4..8], b"ftyp");
        let d = crate::engine::decode(&written).unwrap();
        assert_eq!((d.format, d.px.width, d.px.height), ("heic", 64, 40));
        assert!(d.px.data[0] > 150 && d.px.data[2] < 60, "red-ish first pixel (BGRA in, RGBA out)");
        assert!(crate::engine::compress(&written, &serde_json::json!({"format": "webp"})).is_ok());
    }
}
