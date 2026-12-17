//! EXIF: clean it (orientation reset, optional GPS removal) and embed it into encoded files.

/// Raw TIFF bytes with orientation set to 1 (pixels are already upright) and, when asked,
/// the GPS block emptied and its bytes zeroed. None when the data isn't valid EXIF.
pub fn clean(exif: &[u8], drop_gps: bool) -> Option<Vec<u8>> {
    let mut t = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif).to_vec();
    let le = match t.get(..4)? {
        [b'I', b'I', 42, 0] => true,
        [b'M', b'M', 0, 42] => false,
        _ => return None,
    };
    let u16_at = |t: &[u8], o: usize| t.get(o..o + 2).map(|b| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) });
    let u32_at = |t: &[u8], o: usize| t.get(o..o + 4).map(|b| if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) });
    let ifd0 = u32_at(&t, 4)? as usize;
    let n = u16_at(&t, ifd0)? as usize;
    let mut gps = None;
    for k in 0..n {
        let e = ifd0 + 2 + k * 12;
        match u16_at(&t, e)? {
            0x0112 => {
                let one = if le { [1, 0] } else { [0, 1] };
                t.get_mut(e + 8..e + 10)?.copy_from_slice(&one);
            }
            0x8825 => gps = Some(u32_at(&t, e + 8)? as usize),
            _ => {}
        }
    }
    if let (true, Some(g)) = (drop_gps, gps) {
        let count = u16_at(&t, g)? as usize;
        for k in 0..count {
            let e = g + 2 + k * 12;
            let size = [0, 1, 1, 2, 4, 8, 1, 1, 2, 4, 8, 4, 8].get(u16_at(&t, e + 2)? as usize).copied().unwrap_or(1) * u32_at(&t, e + 4)? as usize;
            if size > 4 {
                let off = u32_at(&t, e + 8)? as usize;
                t.get_mut(off..off + size)?.fill(0);
            }
            t.get_mut(e..e + 12)?.fill(0);
        }
        t.get_mut(g..g + 2)?.fill(0);
    }
    Some(t)
}

/// A JPEG without its EXIF, XMP and IPTC segments (APP1 and APP13). Everything else is kept.
pub fn strip_jpeg(b: &[u8]) -> Vec<u8> {
    let mut out = b[..2.min(b.len())].to_vec();
    let mut i = 2;
    while i + 4 <= b.len() && b[i] == 0xFF {
        let m = b[i + 1];
        if m == 0xDA {
            break; // start of scan: the rest is image data
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        let end = (i + 2 + len).min(b.len());
        if m != 0xE1 && m != 0xED {
            out.extend(&b[i..end]);
        }
        i = end;
    }
    out.extend(&b[i.min(b.len())..]);
    out
}

fn crc(parts: &[&[u8]]) -> u32 {
    let mut c = flate2::Crc::new();
    for p in parts {
        c.update(p);
    }
    c.sum()
}

/// Adds EXIF to a JPEG, PNG or WebP file. Other formats come back unchanged.
pub fn embed(ext: &str, file: Vec<u8>, exif: &[u8], width: u32, height: u32, alpha: bool) -> Vec<u8> {
    match ext {
        "jpg" => {
            if exif.len() + 8 > 65_535 || file.len() < 4 {
                return file;
            }
            // After SOI and the JFIF header, where readers look for it.
            let mut at = 2;
            if file[2..4] == [0xFF, 0xE0] {
                at = 4 + u16::from_be_bytes([file[4], file[5]]) as usize;
            }
            let mut seg = vec![0xFF, 0xE1];
            seg.extend(((exif.len() + 8) as u16).to_be_bytes());
            seg.extend(b"Exif\0\0");
            seg.extend(exif);
            [&file[..at], &seg, &file[at..]].concat()
        }
        "png" => {
            let at = 8 + 25; // signature + IHDR
            let mut chunk = (exif.len() as u32).to_be_bytes().to_vec();
            chunk.extend(b"eXIf");
            chunk.extend(exif);
            chunk.extend(crc(&[b"eXIf", exif]).to_be_bytes());
            [&file[..at], &chunk, &file[at..]].concat()
        }
        "webp" => {
            let mut body = file.get(12..).unwrap_or_default().to_vec();
            if body.starts_with(b"VP8X") {
                body[8] |= 0x08;
            } else {
                let mut x = b"VP8X".to_vec();
                x.extend(10u32.to_le_bytes());
                x.push(0x08 | if alpha { 0x10 } else { 0 });
                x.extend([0, 0, 0]);
                x.extend(&(width - 1).to_le_bytes()[..3]);
                x.extend(&(height - 1).to_le_bytes()[..3]);
                body.splice(0..0, x);
            }
            body.extend(b"EXIF");
            body.extend((exif.len() as u32).to_le_bytes());
            body.extend(exif);
            if exif.len() % 2 == 1 {
                body.push(0);
            }
            let mut out = b"RIFF".to_vec();
            out.extend(((body.len() + 4) as u32).to_le_bytes());
            out.extend(b"WEBP");
            out.extend(body);
            out
        }
        _ => file,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Little-endian TIFF: IFD0 with orientation 6 and a GPS pointer; GPS IFD with a latitude.
    pub fn sample() -> Vec<u8> {
        let mut t = b"II*\0".to_vec();
        t.extend(8u32.to_le_bytes());
        t.extend(2u16.to_le_bytes());
        t.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0]);
        t.extend([0x25, 0x88, 4, 0, 1, 0, 0, 0, 38, 0, 0, 0]);
        t.extend(0u32.to_le_bytes()); // offset 38: GPS IFD
        t.extend(1u16.to_le_bytes());
        t.extend([0x02, 0, 5, 0, 3, 0, 0, 0, 56, 0, 0, 0]);
        t.extend(0u32.to_le_bytes()); // offset 56: 3 rationals
        for v in [30u32, 1, 2, 1, 45, 1] {
            t.extend(v.to_le_bytes());
        }
        t
    }

    #[test]
    fn orientation_resets_and_gps_is_wiped() {
        let kept = clean(&sample(), false).unwrap();
        assert_eq!(kept[18], 1, "orientation");
        assert_eq!(kept[56], 30, "gps kept");
        let wiped = clean(&sample(), true).unwrap();
        assert_eq!(&wiped[38..40], &[0, 0], "gps entry count");
        assert!(wiped[56..].iter().all(|&b| b == 0), "latitude bytes zeroed");
        assert!(clean(b"nope", false).is_none());
    }
}
