//! Video through Windows' own Media Foundation: reads whatever Windows can play and writes MP4 (H.264 or HEVC + AAC).
//! No video codec ships in the app, the same way HEIC, RAW and JPEG XR come from Windows (see wic.rs).
use crate::engine::R;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{Interface, GUID, HSTRING};
use windows::Win32::Graphics::{Direct3D::D3D_DRIVER_TYPE_HARDWARE, Direct3D11::*};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

pub const EXTS: &[&str] = &["mp4", "m4v", "mov", "3gp", "3g2", "mkv", "webm", "avi", "wmv", "asf", "mts", "m2ts", "ts"];
/// What the window's own player can show; other originals are shown as a still frame.
pub const PLAYABLE: &[&str] = &["mp4", "m4v", "mov", "webm"];
const NEEDS: &str = "Windows can't read this video. HEVC, VP9 and AV1 videos need their free (or low-cost) video extensions from the Microsoft Store.";
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const HNS: f64 = 10_000_000.0;

pub fn is_video(p: &Path) -> bool {
    EXTS.contains(&crate::ext_of(p).as_str())
}

fn e(err: windows::core::Error) -> String {
    format!("{err}")
}

fn start() -> R<()> {
    unsafe {
        // Ref-counted and per process; already initialised COM in another mode is fine.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|_| "Windows' video engine is missing. On Windows N editions, install the Media Feature Pack.".to_string())
    }
}

fn pack(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}
fn unpack(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

pub fn has_hevc() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AVAILABLE.get_or_init(|| unsafe {
        if start().is_err() { return false; }
        let ty = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_HEVC };
        let (mut list, mut count) = (std::ptr::null_mut(), 0);
        if MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE, None, Some(&ty), &mut list, &mut count).is_err() {
            return false;
        }
        for n in 0..count {
            std::ptr::drop_in_place(list.add(n as usize));
        }
        windows::Win32::System::Com::CoTaskMemFree(Some(list.cast()));
        count > 0
    })
}

unsafe fn dxgi() -> windows::core::Result<IMFDXGIDeviceManager> {
    let mut device = None;
    D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, Default::default(), D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
        None, D3D11_SDK_VERSION, Some(&mut device), None, None)?;
    let device = device.unwrap();
    let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
    let (mut token, mut manager) = (0, None);
    MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
    let manager = manager.unwrap();
    manager.ResetDevice(&device, token)?;
    Ok(manager)
}

unsafe fn seek(r: &IMFSourceReader, at: i64) -> R<()> {
    let mut pv = PROPVARIANT::default();
    (*pv.Anonymous.Anonymous).vt = windows::Win32::System::Variant::VT_I8;
    (*pv.Anonymous.Anonymous).Anonymous.hVal = at;
    r.SetCurrentPosition(&GUID::zeroed(), &pv).map_err(e)
}

unsafe fn reader(path: &Path, convert: bool) -> R<IMFSourceReader> {
    open_reader(path, convert, None)
}

unsafe fn open_reader(path: &Path, convert: bool, manager: Option<&IMFDXGIDeviceManager>) -> R<IMFSourceReader> {
    let mut a = None;
    MFCreateAttributes(&mut a, 2).map_err(e)?;
    let a = a.ok_or("no attributes")?;
    if let Some(m) = manager {
        a.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, m).map_err(e)?;
        a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).map_err(e)?;
    }
    if convert {
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1).map_err(e)?;
    }
    MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &a).map_err(|_| NEEDS.to_string())
}

unsafe fn seconds(r: &IMFSourceReader) -> f64 {
    r.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).map(|v| v.Anonymous.Anonymous.Anonymous.uhVal as f64 / HNS).unwrap_or(0.0)
}

/// Width, height (as stored), frames per second, rotation, display aspect, codec, HDR, audio.
struct Source {
    w: u32,
    h: u32,
    fps: (u32, u32),
    rotation: u32,
    par: f64,
    codec: &'static str,
    hdr: bool,
    audio: Option<(u32, u32)>,
    seconds: f64,
}

unsafe fn source(r: &IMFSourceReader) -> R<Source> {
    let v = r.GetNativeMediaType(VIDEO, 0).map_err(|_| NEEDS.to_string())?;
    let (w, h) = unpack(v.GetUINT64(&MF_MT_FRAME_SIZE).map_err(e)?);
    let fps = v.GetUINT64(&MF_MT_FRAME_RATE).map(unpack).ok().filter(|f| f.0 > 0 && f.1 > 0).unwrap_or((30, 1));
    let par = v.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).map(unpack).ok().filter(|p| p.0 > 0 && p.1 > 0).map(|p| p.0 as f64 / p.1 as f64).unwrap_or(1.0);
    let sub = v.GetGUID(&MF_MT_SUBTYPE).unwrap_or_default();
    let codec = [(MFVideoFormat_H264, "H.264"), (MFVideoFormat_HEVC, "HEVC"), (MFVideoFormat_VP90, "VP9"), (MFVideoFormat_AV1, "AV1"), (MFVideoFormat_MP4V, "MPEG-4"), (MFVideoFormat_MPEG2, "MPEG-2"), (MFVideoFormat_WMV3, "WMV"), (MFVideoFormat_MJPG, "MJPEG")]
        .iter().find(|(g, _)| *g == sub).map(|(_, n)| *n).unwrap_or("video");
    let tf = v.GetUINT32(&MF_MT_TRANSFER_FUNCTION).unwrap_or(0);
    let hdr = tf == MFVideoTransFunc_2084.0 as u32 || tf == MFVideoTransFunc_HLG.0 as u32;
    let audio = r.GetNativeMediaType(AUDIO, 0).ok().map(|a| (a.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2), a.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(48000)));
    Ok(Source { w, h, fps, rotation: v.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) % 360, par, codec, hdr, audio, seconds: seconds(r) })
}

const WRONG_RATE: &str = "Windows reads this video's frame rate wrong and would drop frames. Save it as MP4 first (for example from the app that recorded it), then compress the MP4.";

/// Windows misreads the frame rate of some files (MKVs written by common recorders read 30 fps as 15) and its
/// decoder then drops every other frame. Measures the real rate from the stored frames' timestamps, without decoding.
unsafe fn check_rate(path: &Path, s: &Source) -> R<()> {
    let r = reader(path, false)?;
    r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(e)?;
    r.SetStreamSelection(VIDEO, true).map_err(e)?;
    let mut ts = vec![];
    for _ in 0..48 {
        let (mut flags, mut t, mut sample) = (0u32, 0i64, None);
        if r.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut t), Some(&mut sample)).is_err() || flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            break;
        }
        if sample.is_some() {
            ts.push(t);
        }
    }
    ts.sort_unstable();
    let mut gaps: Vec<i64> = ts.windows(2).map(|w| w[1] - w[0]).filter(|&d| d > 0).collect();
    if gaps.len() < 8 {
        return Ok(());
    }
    gaps.sort_unstable();
    let real = HNS / gaps[gaps.len() / 2] as f64;
    if real > s.fps.0 as f64 / s.fps.1 as f64 * 1.3 { Err(WRONG_RATE.into()) } else { Ok(()) }
}

/// The queue's view of a video, in the same shape as an image's metadata.
pub fn probe(path: &Path) -> R<Value> {
    start()?;
    let s = unsafe { source(&reader(path, false)?)? };
    unsafe { check_rate(path, &s)? };
    let dw = (s.w as f64 * s.par).round() as u32;
    let (width, height) = if s.rotation % 180 == 90 { (s.h, dw) } else { (dw, s.h) };
    Ok(json!({"kind": "video", "format": "video", "width": width, "height": height, "seconds": s.seconds, "fps": (s.fps.0 as f64 / s.fps.1 as f64 * 100.0).round() / 100.0,
        "codec": s.codec, "hdr": s.hdr, "audio": s.audio.is_some(), "bytes": std::fs::metadata(path).map(|m| m.len()).unwrap_or(0), "hasAlpha": false,
        "thumbnail": poster(path, 96).ok().map(|png| format!("data:image/png;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, png)))}))
}

/// What to make, worked out from the options and the source.
#[derive(Clone, Default)]
struct Plan {
    w: u32,
    h: u32,
    fps: (u32, u32),
    quality: Option<u32>,
    bitrate: u32,
    audio: Option<u32>,
    gpu: bool,
    hevc: bool,
    rotation: u32,
    start: i64,
    end: i64,
    cut_end: bool,
}

fn even(v: f64) -> u32 {
    ((v / 2.0).round() as u32 * 2).max(2)
}

/// Options: {preset: balanced|quality|small|web|size, maxHeight, fps, audio: aac128|aac96|none, targetMB}.
fn plan(s: &Source, o: &Value) -> R<(Plan, Vec<&'static str>)> {
    let preset = o["preset"].as_str().unwrap_or("balanced");
    let hevc = o["codec"] == "hevc";
    if hevc && !has_hevc() { return Err("HEVC unavailable".into()); }
    let rotation = (s.rotation + if o["rotate"] == true { 90 } else { 0 }) % 360;
    let start = o["start"].as_f64().unwrap_or(0.0);
    let end = o["end"].as_f64().filter(|&v| v != 0.0).unwrap_or(s.seconds);
    let end = if s.seconds > 0.0 { end.min(s.seconds) } else { end };
    if start < 0.0 || end < 0.0 || (end <= start && (start > 0.0 || s.seconds > 0.0)) {
        return Err("Invalid trim".into());
    }
    let mut warnings = vec![];
    // Short-side caps, so "1080p" means the same for portrait and landscape videos.
    let preset_cap = match preset { "balanced" | "small" | "web" => 1080, _ => 0 };
    let cap = o["maxHeight"].as_f64().map(|v| v as u32).unwrap_or(preset_cap);
    let cap = if cap == 0 { u32::MAX } else { cap };
    let dw = s.w as f64 * s.par;
    let short = dw.min(s.h as f64);
    // H.264 tops out at 4096 pixels on the long side in the levels players support.
    let mut scale = (cap as f64 / short).min(4096.0 / dw.max(s.h as f64)).min(1.0);
    let src_fps = s.fps.0 as f64 / s.fps.1 as f64;
    let fps_cap = match (o["fps"].as_f64().unwrap_or(0.0) as u64, preset) { (0, "web") => 30, (f, _) => f };
    let fps = if fps_cap > 0 && src_fps > fps_cap as f64 + 0.5 { (fps_cap as u32, 1) } else { s.fps };
    let rate = fps.0 as f64 / fps.1 as f64;
    let audio = if s.audio.is_none() { None } else {
        match o["audio"].as_str().unwrap_or("aac128") { "none" => None, "aac96" => Some(12_000), "aac160" => Some(20_000), _ => Some(16_000) }
    };
    let quality = if preset == "size" { None } else { o["quality"].as_f64().map(|q| q.clamp(1.0, 100.0) as u32) }.or(match preset { "quality" => Some(70), "small" => Some(35), "web" => Some(40), "size" => None, _ => Some(45) });
    let mut bitrate = 0u32;
    if quality.is_none() {
        let target = o["targetMB"].as_f64().filter(|t| *t > 0.0).ok_or("Choose a size to fit.")? * 1_000_000.0;
        let secs = (end - start).max(0.1);
        let audio_bits = audio.map(|a| a as f64 * 8.0).unwrap_or(0.0);
        // 4% for the MP4 container and the encoder's own variation.
        let video = target * 8.0 * 0.96 / secs - audio_bits;
        if video < 80_000.0 {
            return Err("That size is too small for a video this long. Choose a bigger size or turn the sound off.".into());
        }
        // Below ~0.035 bits per pixel H.264 falls apart; shrink the picture instead.
        let px = video / (0.035 * rate);
        let fit = (px / (dw * s.h as f64 * scale * scale)).sqrt();
        if fit < 1.0 {
            scale *= fit.max(240.0 / short.max(1.0)).min(1.0);
            warnings.push("The picture was made smaller to fit the size.");
        }
        bitrate = video as u32;
    }
    let (w, h) = (even(dw * scale), even(s.h as f64 * scale));
    if bitrate == 0 {
        bitrate = (w as f64 * h as f64 * rate * 0.12) as u32;
    }
    if s.hdr {
        warnings.push("This is an HDR video. The copy uses normal colours, so it may look duller than the original.");
    }
    Ok((Plan { w, h, fps, quality, bitrate, audio, hevc, rotation, start: (start * HNS) as i64, end: (end * HNS) as i64, cut_end: end < s.seconds || (s.seconds == 0.0 && end > 0.0), gpu: hevc || o["gpu"].as_bool().unwrap_or(true) }, warnings))
}

unsafe fn video_type(sub: &GUID, p: &Plan) -> R<IMFMediaType> {
    let t = MFCreateMediaType().map_err(e)?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(e)?;
    t.SetGUID(&MF_MT_SUBTYPE, sub).map_err(e)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, pack(p.w, p.h)).map_err(e)?;
    t.SetUINT64(&MF_MT_FRAME_RATE, pack(p.fps.0, p.fps.1)).map_err(e)?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1)).map_err(e)?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(e)?;
    Ok(t)
}

unsafe fn pcm(channels: u32, rate: u32) -> R<IMFMediaType> {
    let t = MFCreateMediaType().map_err(e)?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(e)?;
    t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).map_err(e)?;
    t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).map_err(e)?;
    t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels).map_err(e)?;
    t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate).map_err(e)?;
    t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, channels * 2).map_err(e)?;
    t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, channels * 2 * rate).map_err(e)?;
    Ok(t)
}

/// One pass from source to MP4. Returns the warnings it ran into.
unsafe fn encode(src: &Path, dst: &Path, s: &Source, p: &Plan, manager: Option<&IMFDXGIDeviceManager>, progress: &dyn Fn(f64), cancel: &AtomicBool) -> R<Vec<&'static str>> {
    let mut warnings = vec![];
    let r = open_reader(src, true, manager)?;
    r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(e)?;
    r.SetStreamSelection(VIDEO, true).map_err(e)?;
    // With no frame-rate cap, leave the rate out so Windows' processor never converts it.
    let want = video_type(&MFVideoFormat_NV12, p)?;
    if p.fps == s.fps {
        want.DeleteItem(&MF_MT_FRAME_RATE).map_err(e)?;
    }
    r.SetCurrentMediaType(VIDEO, None, &want).map_err(|_| NEEDS.to_string())?;
    // AAC takes 44.1 or 48 kHz, mono or stereo.
    let mut audio = None;
    if let (Some(bps), Some((ch, rate))) = (p.audio, s.audio) {
        let (ch, rate) = (ch.clamp(1, 2), if rate == 44_100 { 44_100 } else { 48_000 });
        if r.SetStreamSelection(AUDIO, true).is_ok() && r.SetCurrentMediaType(AUDIO, None, &pcm(ch, rate)?).is_ok() {
            audio = Some((bps, ch, rate));
        } else {
            let _ = r.SetStreamSelection(AUDIO, false);
            warnings.push("The sound couldn't be read, so the copy is silent.");
        }
    }

    let mut a = None;
    MFCreateAttributes(&mut a, 3).map_err(e)?;
    let a = a.ok_or("no attributes")?;
    a.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4).map_err(e)?;
    // The graphics card's encoder (NVIDIA, AMD, Intel) gives far better quality per byte than Windows' software one.
    if p.gpu {
        a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).map_err(e)?;
    }
    if let Some(m) = manager {
        a.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, m).map_err(e)?;
        a.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1).map_err(e)?;
    }
    // Not MF_MPEG4SINK_MOOV_BEFORE_MDAT: it leaves the chunk offsets wrong. faststart() moves the index instead.
    let w = MFCreateSinkWriterFromURL(&HSTRING::from(dst.as_os_str()), None::<&IMFByteStream>, &a).map_err(e)?;

    let out = video_type(if p.hevc { &MFVideoFormat_HEVC } else { &MFVideoFormat_H264 }, p)?;
    out.SetUINT32(&MF_MT_AVG_BITRATE, p.bitrate).map_err(e)?;
    out.SetUINT32(&MF_MT_MPEG2_PROFILE, if p.hevc { eAVEncH265VProfile_Main_420_8.0 } else { eAVEncH264VProfile_High.0 } as u32).map_err(e)?;
    if p.rotation != 0 {
        out.SetUINT32(&MF_MT_VIDEO_ROTATION, p.rotation).map_err(e)?;
    }
    let vs = w.AddStream(&out).map_err(e)?;
    let mut params = None;
    MFCreateAttributes(&mut params, 2).map_err(e)?;
    let params = params.ok_or("no attributes")?;
    match p.quality {
        Some(q) => {
            params.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_Quality.0 as u32).map_err(e)?;
            params.SetUINT32(&CODECAPI_AVEncCommonQuality, q).map_err(e)?;
        }
        None => {
            params.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32).map_err(e)?;
            params.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, p.bitrate).map_err(e)?;
        }
    }
    w.SetInputMediaType(vs, &video_type(&MFVideoFormat_NV12, p)?, &params).map_err(e)?;
    let mut as_ = None;
    if let Some((bps, ch, rate)) = audio {
        let t = MFCreateMediaType().map_err(e)?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(e)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC).map_err(e)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).map_err(e)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, ch).map_err(e)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate).map_err(e)?;
        t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bps).map_err(e)?;
        let i = w.AddStream(&t).map_err(e)?;
        w.SetInputMediaType(i, &r.GetCurrentMediaType(AUDIO).map_err(e)?, None::<&IMFAttributes>).map_err(e)?;
        as_ = Some(i);
    }
    if p.start > 0 { seek(&r, p.start)?; }
    w.BeginWriting().map_err(e)?;

    // Read whichever stream is behind, so sound and picture stay interleaved.
    let (mut v_done, mut a_done) = (false, as_.is_none());
    let (mut v_ts, mut a_ts, mut base) = (0i64, 0i64, None::<i64>);
    let period = (HNS * p.fps.1 as f64 / p.fps.0 as f64) as i64;
    let mut next_frame = 0i64;
    let capped = p.fps != s.fps;
    let (mut frames, mut last_report) = (0u64, -1i64);
    let total = p.end - p.start;
    while !(v_done && a_done) {
        if cancel.load(Ordering::SeqCst) {
            return Err("Cancelled".into());
        }
        let video = !v_done && (a_done || v_ts <= a_ts);
        let (stream, sink) = if video { (VIDEO, vs) } else { (AUDIO, as_.unwrap_or(0)) };
        let (mut flags, mut ts, mut sample) = (0u32, 0i64, None);
        r.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample)).map_err(|_| NEEDS.to_string())?;
        let t = ts - *base.get_or_insert(if p.start > 0 { p.start } else { ts });
        if video { v_ts = t } else { a_ts = t }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 || (p.cut_end && t >= total) {
            if video { v_done = true } else { a_done = true }
            continue;
        }
        if p.start > 0 && t < 0 { continue; }
        let t = t.max(0);
        if flags & MF_SOURCE_READERF_STREAMTICK.0 as u32 != 0 {
            let _ = w.SendStreamTick(sink, t);
        }
        let Some(sample) = sample else { continue };
        if video {
            // Frame-rate cap: keep the first frame of each new period, drop the rest. Without a cap every frame is
            // kept: Windows reports some MKV frame rates wrong, so the source's own rate is never trusted for dropping.
            if capped {
                if t < next_frame - period / 4 {
                    continue;
                }
                next_frame = t.max(next_frame) + period;
                sample.SetSampleDuration(period).map_err(e)?;
            }
            frames += 1;
        }
        sample.SetSampleTime(t).map_err(e)?;
        w.WriteSample(sink, &sample).map_err(e)?;
        if video && total > 0 && t * 200 / total != last_report {
            last_report = t * 200 / total;
            progress((t as f64 / total as f64).min(0.99));
        }
    }
    if frames == 0 {
        return Err(NEEDS.into());
    }
    w.Finalize().map_err(e)?;
    drop(w);
    if faststart(dst).is_err() {
        warnings.push("The video plays only after it has fully downloaded.");
    }
    Ok(warnings)
}

/// Moves the MP4 index (moov) in front of the media data, as qt-faststart does, so a video starts playing on the
/// web before it has fully downloaded. Leaves the file as it was if anything looks unusual.
fn faststart(path: &Path) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let bad = || std::io::Error::other("unexpected MP4 layout");
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    let mut boxes = vec![];
    let mut pos = 0u64;
    while pos + 8 <= len {
        let mut h = [0u8; 16];
        f.seek(SeekFrom::Start(pos))?;
        f.read_exact(&mut h[..8])?;
        let mut size = u32::from_be_bytes(h[..4].try_into().unwrap()) as u64;
        if size == 1 {
            f.read_exact(&mut h[8..])?;
            size = u64::from_be_bytes(h[8..].try_into().unwrap());
        } else if size == 0 {
            size = len - pos;
        }
        if size < 8 || pos + size > len {
            return Err(bad());
        }
        boxes.push((<[u8; 4]>::try_from(&h[4..8]).unwrap(), pos, size));
        pos += size;
    }
    let find = |t: &[u8; 4]| boxes.iter().position(|b| &b.0 == t);
    let (Some(moov), Some(mdat)) = (find(b"moov"), find(b"mdat")) else { return Err(bad()) };
    if moov < mdat {
        return Ok(());
    }
    let (_, at, size) = boxes[moov];
    let mut index = vec![0u8; size as usize];
    f.seek(SeekFrom::Start(at))?;
    f.read_exact(&mut index)?;
    if !shift_offsets(&mut index[8..], size) {
        return Err(bad());
    }
    let tmp = path.with_extension("faststart");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
    for (i, &(_, at, size)) in boxes.iter().enumerate() {
        if i == mdat {
            out.write_all(&index)?;
        }
        if i != moov {
            f.seek(SeekFrom::Start(at))?;
            std::io::copy(&mut (&mut f).take(size), &mut out)?;
        }
    }
    out.flush()?;
    drop((out, f));
    std::fs::rename(&tmp, path)
}

/// Adds `by` to every chunk offset (stco, co64) inside the boxes in `b`. False if a 32-bit offset would overflow.
fn shift_offsets(b: &mut [u8], by: u64) -> bool {
    let mut i = 0;
    while i + 8 <= b.len() {
        let size = u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        if size < 8 || i + size > b.len() {
            return false;
        }
        let kind: [u8; 4] = b[i + 4..i + 8].try_into().unwrap();
        let body = &mut b[i + 8..i + size];
        match &kind {
            b"trak" | b"mdia" | b"minf" | b"stbl" => {
                if !shift_offsets(body, by) {
                    return false;
                }
            }
            t @ (b"stco" | b"co64") => {
                let wide = t == b"co64";
                let n = u32::from_be_bytes(body[4..8].try_into().unwrap()) as usize;
                let w = if wide { 8 } else { 4 };
                if body.len() < 8 + n * w {
                    return false;
                }
                for k in 0..n {
                    let c = &mut body[8 + k * w..8 + (k + 1) * w];
                    if wide {
                        let v = u64::from_be_bytes((&*c).try_into().unwrap()) + by;
                        c.copy_from_slice(&v.to_be_bytes());
                    } else {
                        let Some(v) = u32::try_from(u32::from_be_bytes((&*c).try_into().unwrap()) as u64 + by).ok() else { return false };
                        c.copy_from_slice(&v.to_be_bytes());
                    }
                }
            }
            _ => {}
        }
        i += size;
    }
    true
}

/// Compresses one video to an MP4 at `dst` (never touching `src`). One video at a time: the encoder already uses
/// every core, or the graphics card.
pub fn transcode(src: &Path, dst: &Path, o: &Value, progress: &dyn Fn(f64), cancel: &AtomicBool) -> R<Value> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if cancel.load(Ordering::SeqCst) { return Err("Cancelled".into()); }
    start()?;
    let started = std::time::Instant::now();
    let s = unsafe { source(&reader(src, false)?)? };
    unsafe { check_rate(src, &s)? };
    let (mut p, mut warnings) = plan(&s, o)?;
    let original = std::fs::metadata(src).map_err(|e| e.to_string())?.len();
    let mut manager = if p.gpu { unsafe { dxgi().ok() } } else { None };
    let mut run = |p: &Plan| {
        if cancel.load(Ordering::SeqCst) { return Err("Cancelled".into()); }
        let mut r = unsafe { encode(src, dst, &s, p, manager.as_ref(), progress, cancel) };
        if r.is_err() && manager.is_some() && !cancel.load(Ordering::SeqCst) {
            manager = None;
            let _ = std::fs::remove_file(dst);
            r = unsafe { encode(src, dst, &s, p, None, progress, cancel) };
        }
        if r.is_err() {
            let _ = std::fs::remove_file(dst);
        }
        r
    };
    warnings.extend(run(&p)?);
    // A size target is one pass; if the encoder overshot, try once more with the difference taken off.
    if let Some(target) = o["targetMB"].as_f64().filter(|_| p.quality.is_none()) {
        let got = std::fs::metadata(dst).map(|m| m.len()).unwrap_or(0) as f64;
        if got > target * 1_000_000.0 {
            p.bitrate = (p.bitrate as f64 * target * 1_000_000.0 / got * 0.94) as u32;
            warnings.extend(run(&p)?);
        }
    }
    if cancel.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(dst);
        return Err("Cancelled".into());
    }
    let mut bytes = std::fs::metadata(dst).map_err(|e| e.to_string())?.len();
    let mut ext = "mp4".to_string();
    // Never undo an explicit edit (especially removing audio) just because the result grew.
    let edited = p.rotation != s.rotation || p.start > 0 || p.cut_end
        || (p.audio.is_none() && s.audio.is_some()) || p.hevc;
    let kept = bytes >= original && !edited;
    if kept {
        // Not smaller: hand back the original unchanged, like images do.
        ext = crate::ext_of(src);
        let _ = std::fs::remove_file(dst);
        std::fs::copy(src, dst.with_extension(&ext)).map_err(|e| e.to_string())?;
        bytes = original;
    }
    progress(1.0);
    let (width, height) = if kept { (s.w, s.h) } else { (p.w, p.h) };
    let (width, height) = if p.rotation % 180 == 90 { (height, width) } else { (width, height) };
    Ok(json!({"originalBytes": original, "bytes": bytes, "savings": ((1.0 - bytes as f64 / original as f64) * 1000.0).round() / 10.0,
        "extension": ext, "width": width, "height": height, "seconds": (p.end - p.start) as f64 / HNS, "start": p.start as f64 / HNS, "dxgi": manager.is_some(), "keptOriginal": kept, "warnings": warnings,
        "targetMet": o["targetMB"].as_f64().filter(|_| p.quality.is_none()).map(|mb| bytes as f64 <= mb * 1_000_000.0),
        "quality": p.quality, "duration": started.elapsed().as_millis() as u64, "kind": "video"}))
}

/// A still frame for the queue and the preview, as PNG, at most `max` pixels on the long side.
pub fn poster(src: &Path, max: u32) -> R<Vec<u8>> {
    start()?;
    unsafe {
        let r = reader(src, true)?;
        let s = source(&r)?;
        let dw = s.w as f64 * s.par;
        let scale = (max as f64 / dw.max(s.h as f64)).min(1.0);
        let p = Plan { w: even(dw * scale), h: even(s.h as f64 * scale), fps: s.fps, quality: None, bitrate: 0, ..Plan::default() };
        r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(e)?;
        r.SetStreamSelection(VIDEO, true).map_err(e)?;
        r.SetCurrentMediaType(VIDEO, None, &video_type(&MFVideoFormat_NV12, &p)?).map_err(|_| NEEDS.to_string())?;
        let mut fallback = None;
        'positions: for fraction in [0.1, 0.3, 0.5] {
            let at = (s.seconds * fraction * HNS) as i64;
            let _ = seek(&r, at);
            for _ in 0..30 {
                let (mut flags, mut sample) = (0u32, None);
                r.ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample)).map_err(|_| NEEDS.to_string())?;
                if let Some(sample) = sample {
                    let buf = sample.ConvertToContiguousBuffer().map_err(e)?;
                    let len = buf.GetCurrentLength().map_err(e)? as usize;
                    let (mut ptr, mut pitch) = (std::ptr::null_mut(), 0i32);
                    let b2 = buf.cast::<IMF2DBuffer>().map_err(e)?;
                    b2.Lock2D(&mut ptr, &mut pitch).map_err(e)?;
                    let pitch = pitch.unsigned_abs() as usize;
                    let rows = if pitch > 0 { len * 2 / 3 / pitch } else { 0 };
                    let data = std::slice::from_raw_parts(ptr, len.min(pitch * rows * 3 / 2));
                    let px = nv12_to_rgba(data, pitch, rows.max(p.h as usize), p.w, p.h);
                    let _ = b2.Unlock2D();
                    let mut img = image::RgbaImage::from_raw(p.w, p.h, px).ok_or("bad frame")?;
                    img = match s.rotation { 90 => image::imageops::rotate270(&img), 180 => image::imageops::rotate180(&img), 270 => image::imageops::rotate90(&img), _ => img };
                    let light: u64 = img.pixels().map(|c| (54*c[0] as u64 + 183*c[1] as u64 + 19*c[2] as u64) / 256).sum();
                    let visible = light > 16 * img.width() as u64 * img.height() as u64;
                    fallback = Some(img);
                    if visible { break 'positions; }
                    break;
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { break; }
            }
        }
        if let Some(img) = fallback {
            return crate::engine::png_fast(&crate::engine::Pixels { width: img.width(), height: img.height(), data: img.into_raw() });
        }
        Err(NEEDS.into())
    }
}

/// NV12 (Y plane, then interleaved U/V at half size) to RGBA, BT.709 limited range (BT.601 below HD).
fn nv12_to_rgba(d: &[u8], pitch: usize, rows: usize, w: u32, h: u32) -> Vec<u8> {
    let hd = h >= 720;
    let (rv, gu, gv, bu) = if hd { (1.793, 0.213, 0.533, 2.112) } else { (1.596, 0.392, 0.813, 2.017) };
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    let at = |i: usize| *d.get(i).unwrap_or(&128) as f32;
    for y in 0..h as usize {
        for x in 0..w as usize {
            let l = (at(y * pitch + x) - 16.0) * 1.164;
            let c = pitch * rows + (y / 2) * pitch + (x / 2) * 2;
            let (u, v) = (at(c) - 128.0, at(c + 1) - 128.0);
            let px = [l + rv * v, l - gu * u - gv * v, l + bu * u];
            out.extend(px.map(|c| c.round().clamp(0.0, 255.0) as u8));
            out.push(255);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a short clip with Windows' own encoder, then compresses it: smaller, same length, rotation kept.
    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("squeeze-video-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("in.mp4");
        unsafe { make_clip(&src, 320, 240, 60) };
        let meta = probe(&src).unwrap();
        assert_eq!((meta["width"].as_u64(), meta["height"].as_u64()), (Some(320), Some(240)));
        assert!((meta["seconds"].as_f64().unwrap() - 2.0).abs() < 0.1, "{meta}");
        let dst = dir.join("out.mp4");
        let info = transcode(&src, &dst, &json!({"preset": "small", "maxHeight": 120}), &|_| {}, &AtomicBool::new(false)).unwrap();
        let out = probe(&dst.with_extension(info["extension"].as_str().unwrap())).unwrap();
        assert!((out["seconds"].as_f64().unwrap() - 2.0).abs() < 0.15, "{out}");
        assert_eq!(out["height"], 120, "capped at 120p: {out}");
        assert!(poster(&src, 64).unwrap().starts_with(b"\x89PNG"));
        let source = unsafe { source(&reader(&src, false).unwrap()).unwrap() };
        let large = Source { w: 3840, h: 2160, ..source };
        let balanced = plan(&large, &json!({})).unwrap().0;
        assert_eq!((balanced.w, balanced.h, balanced.quality, balanced.cut_end), (1920, 1080, Some(45), false));
        let edit = transcode(&src, &dst, &json!({"start":0.5,"end":1.5,"rotate":true,"gpu":false}), &|_| {}, &AtomicBool::new(false)).unwrap();
        let out = probe(&dst).unwrap();
        assert_eq!(out["width"], 240, "{edit}");
        assert!((out["seconds"].as_f64().unwrap() - 1.0).abs() < 0.1, "{out}");
        assert!(transcode(&src, &dst, &json!({"start":3}), &|_| {}, &AtomicBool::new(false)).is_err());
        let cancelled = transcode(&src, &dir.join("c.mp4"), &json!({}), &|_| {}, &AtomicBool::new(true));
        assert!(cancelled.is_err() && !dir.join("c.mp4").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Moving gradient at 30 fps, H.264 at a high bitrate, the way a phone writes it.
    unsafe fn make_clip(path: &Path, w: u32, h: u32, frames: u32) {
        start().unwrap();
        let p = Plan { w, h, fps: (30, 1), quality: None, bitrate: 8_000_000, ..Plan::default() };
        let wr = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None::<&IMFByteStream>, None::<&IMFAttributes>).unwrap();
        let out = video_type(&MFVideoFormat_H264, &p).unwrap();
        out.SetUINT32(&MF_MT_AVG_BITRATE, p.bitrate).unwrap();
        let s = wr.AddStream(&out).unwrap();
        wr.SetInputMediaType(s, &video_type(&MFVideoFormat_NV12, &p).unwrap(), None::<&IMFAttributes>).unwrap();
        wr.BeginWriting().unwrap();
        let size = (w * h * 3 / 2) as usize;
        for f in 0..frames {
            let buf = MFCreateMemoryBuffer(size as u32).unwrap();
            let mut ptr = std::ptr::null_mut();
            buf.Lock(&mut ptr, None, None).unwrap();
            let d = std::slice::from_raw_parts_mut(ptr, size);
            for (i, b) in d.iter_mut().enumerate() {
                *b = if i < (w * h) as usize { ((i as u32 % w + f * 4) % 220 + 16) as u8 } else { 128 };
            }
            buf.Unlock().unwrap();
            buf.SetCurrentLength(size as u32).unwrap();
            let smp = MFCreateSample().unwrap();
            smp.AddBuffer(&buf).unwrap();
            smp.SetSampleTime(f as i64 * 333_333).unwrap();
            smp.SetSampleDuration(333_333).unwrap();
            wr.WriteSample(s, &smp).unwrap();
        }
        wr.Finalize().unwrap();
    }
}
