#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod cli;
mod engine;
mod meta;
mod pdf;
mod psd;
mod video;
mod wic;

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

type R<T> = Result<T, String>;
const IMAGE_BASE: &str = "http://squeeze.localhost";
pub const VALID: &[&str] = &["mp4", "m4v", "mov", "3gp", "3g2", "mkv", "webm", "avi", "wmv", "asf", "mts", "m2ts", "ts", "jpg", "jpeg", "png", "webp", "avif", "heic", "heif", "jxl", "bmp", "tif", "tiff", "gif", "svg", "pdf", "psd", "psb", "jxr", "wdp", "hdp", "ico", "tga", "qoi", "hdr", "dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2", "raf", "orf", "rw2", "pef", "srw", "x3f", "3fr", "iiq", "erf", "mrw", "dcr", "kdc", "mos", "rwl"];
const BROWSER_READABLE: &[&str] = &["jpg", "jpeg", "png", "webp", "avif", "bmp", "pdf"];

#[derive(Default)]
struct Stop {
    flag: AtomicBool,
    wake: tokio::sync::Notify,
}

impl Stop {
    fn request(&self) {
        self.flag.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }
}

struct Item {
    stop: Arc<Stop>,
    id: String,
    name: String,
    path: PathBuf,
    source: Option<PathBuf>,
    meta: Value,
    status: &'static str,
    result: Value,
    error: Option<String>,
    screen: Option<Option<PathBuf>>,
    original: Option<PathBuf>,
    output: Option<PathBuf>,
    output_screen: Option<PathBuf>,
}

impl Item {
    fn serial(&self) -> Value {
        let mut v = self.meta.clone();
        v["id"] = json!(self.id);
        v["name"] = json!(self.name);
        v["status"] = json!(self.status);
        v["result"] = self.result.clone();
        v["error"] = json!(self.error);
        v
    }
}

#[derive(Default)]
struct Inner {
    items: Vec<Item>,
    prefs: Value,
    pref_path: PathBuf,
    active: bool,
    last_saved: Option<PathBuf>,
    paste_count: u32,
    watching: Option<Arc<AtomicBool>>,
}

struct Studio {
    inner: Mutex<Inner>,
    temp: PathBuf,
    mica: bool,
    cancelled: AtomicBool,
}

impl Studio {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn ar(&self) -> bool {
        self.lock().prefs["language"] == "ar"
    }
}

fn emit(app: &AppHandle, event: Value) {
    let _ = app.emit("studio-event", event);
}
fn emit_item(app: &AppHandle, st: &Studio, id: &str) {
    let v = st.lock().items.iter().find(|i| i.id == id).map(Item::serial);
    if let Some(item) = v {
        emit(app, json!({"type": "item", "item": item}));
    }
}
fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}
pub fn ext_of(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

pub fn safe_name(name: &str) -> String {
    let mut n: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || (c as u32) < 32 { '_' } else { c }).collect();
    n = n.trim_start_matches('.').trim_end_matches(['.', ' ']).chars().take(180).collect();
    if n.is_empty() {
        n = "image".into();
    }
    let stem = n.split(['.', ' ']).next().unwrap_or("").to_ascii_lowercase();
    let reserved = ["con", "prn", "aux", "nul"].contains(&stem.as_str())
        || ((stem.starts_with("com") || stem.starts_with("lpt")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit() && stem.as_bytes()[3] != b'0');
    if reserved {
        n.insert(0, '_');
    }
    n
}

/// A file name from the user's template. Without {name} the template is a suffix, as before.
/// Tokens: {name} {w} {h} {q} {format}.
pub fn output_name(template: &str, stem: &str, result: &Value) -> String {
    let t: String = template.chars().map(|c| if "<>:\"/\\|?*".contains(c) || (c as u32) < 32 { '_' } else { c }).take(80).collect();
    let ext = result["extension"].as_str().unwrap_or("bin");
    let base = if t.contains("{name}") { t.replace("{name}", stem) } else { format!("{stem}{t}") };
    let num = |k: &str| result[k].as_u64().map(|n| n.to_string()).unwrap_or_default();
    let base = base.replace("{w}", &num("width")).replace("{h}", &num("height")).replace("{q}", &num("quality")).replace("{format}", ext);
    safe_name(&format!("{base}.{ext}"))
}

/// Copies a finished file to a free name in `dir` without loading it into memory.
pub fn copy_unique(dir: &Path, name: &str, from: &Path) -> R<PathBuf> {
    let reserved = write_unique(dir, name, &[])?;
    std::fs::copy(from, &reserved).map_err(|e| {
        let _ = std::fs::remove_file(&reserved);
        e.to_string()
    })?;
    Ok(reserved)
}

/// Moves a finished file to a free name in `dir`, never replacing anything already there.
pub fn move_unique(dir: &Path, name: &str, from: &Path) -> R<PathBuf> {
    // Reserve the name with an empty file, then put the real one in its place.
    let reserved = write_unique(dir, name, &[])?;
    std::fs::rename(from, &reserved).or_else(|_| std::fs::copy(from, &reserved).map(|_| ()).and_then(|_| std::fs::remove_file(from))).map_err(|e| {
        let _ = std::fs::remove_file(&reserved);
        e.to_string()
    })?;
    Ok(reserved)
}

/// Exclusive creation: never overwrites an original or an earlier result.
pub fn write_unique(dir: &Path, name: &str, data: &[u8]) -> R<PathBuf> {
    use std::io::Write;
    let safe = safe_name(name);
    let (stem, ext) = match safe.rfind('.') {
        Some(i) if i > 0 => (&safe[..i], &safe[i..]),
        _ => (safe.as_str(), ""),
    };
    for i in 0..10_000 {
        let dest = dir.join(if i == 0 { safe.clone() } else { format!("{stem} ({i}){ext}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&dest) {
            Ok(mut f) => {
                f.write_all(data).map_err(|e| e.to_string())?;
                return Ok(dest);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Too many duplicate filenames. Choose another folder.".into())
}

// ---------- dialogs (with a file-driven hook for the end-to-end test) ----------

fn test_dialog(key: &str) -> Option<Value> {
    let file = std::env::var("SQUEEZE_TEST_DIALOG").ok()?;
    let v: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    Some(v[key].clone())
}

async fn pick(app: &AppHandle, filters: Option<[String; 3]>) -> Option<Vec<PathBuf>> {
    if let Some(v) = test_dialog("open") {
        return v.as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(PathBuf::from)).collect());
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut d = app.dialog().file();
        if let Some(w) = window(&app) {
            d = d.set_parent(&w);
        }
        let to_paths = |v: Vec<tauri_plugin_dialog::FilePath>| v.into_iter().filter_map(|p| p.into_path().ok()).collect();
        if let Some([all, images, videos]) = filters {
            let stills: Vec<_> = VALID.iter().copied().filter(|e| *e != "pdf" && !video::EXTS.contains(e)).collect();
            d.add_filter(all, VALID).add_filter(images, &stills).add_filter("PDF", &["pdf"])
                .add_filter(videos, video::EXTS).blocking_pick_files().map(to_paths)
        } else {
            d.blocking_pick_folder().and_then(|p| p.into_path().ok()).map(|p| vec![p])
        }
    })
    .await
    .ok()
    .flatten()
}

async fn save_dialog(app: &AppHandle, default: String, ext: String) -> Option<PathBuf> {
    if let Some(v) = test_dialog("save") {
        return v.as_str().map(PathBuf::from);
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut d = app.dialog().file().set_file_name(default).add_filter(ext.to_uppercase(), &[ext.as_str()]);
        if let Some(w) = window(&app) {
            d = d.set_parent(&w);
        }
        d.blocking_save_file().and_then(|p| p.into_path().ok())
    })
    .await
    .ok()
    .flatten()
}

// ---------- importing ----------

async fn add_paths(app: &AppHandle, st: &Arc<Studio>, paths: Vec<PathBuf>) -> R<Value> {
    if st.lock().active {
        return Err("Wait for compression to finish before adding files.".into());
    }
    if paths.len() > 2000 {
        return Err("Choose up to 2000 files at a time.".into());
    }
    let (mut output, mut errors) = (vec![], vec![]);
    let mut queue: std::collections::VecDeque<PathBuf> = paths.into();
    while let Some(p) = queue.pop_front() {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let res: R<Option<Value>> = async {
            let md = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            if md.file_type().is_symlink() {
                return Ok(None);
            }
            if md.is_dir() {
                for entry in std::fs::read_dir(&p).map_err(|e| e.to_string())?.flatten() {
                    queue.push_back(entry.path());
                }
                if queue.len() > 10_000 {
                    return Err("Folder contains too many files.".into());
                }
                return Ok(None);
            }
            if !md.is_file() || !VALID.contains(&ext_of(&p).as_str()) {
                return Ok(None);
            }
            {
                let inner = st.lock();
                if inner.items.len() >= 2000 {
                    return Err("Queue limit is 2000 files.".into());
                }
                if inner.items.iter().any(|i| i.source.as_deref() == Some(p.as_path())) {
                    return Ok(None);
                }
            }
            let id = uuid::Uuid::new_v4().to_string();
            let snapshot = st.temp.join(format!("{id}-input.{}", ext_of(&p)));
            // Videos can be gigabytes: a hard link costs nothing when the source is on the same drive.
            let is_video = video::is_video(&p);
            if !is_video || std::fs::hard_link(&p, &snapshot).is_err() {
                std::fs::copy(&p, &snapshot).map_err(|e| e.to_string())?;
            }
            let snap = snapshot.clone();
            let meta = tauri::async_runtime::spawn_blocking(move || if is_video { video::probe(&snap) } else { std::fs::read(&snap).map_err(|e| e.to_string()).and_then(|b| if pdf::is_pdf(&b) { pdf::inspect(&b) } else { engine::inspect(&b) }) })
                .await
                .map_err(|e| e.to_string())?;
            let meta = match meta {
                Ok(m) => m,
                Err(e) => {
                    let _ = std::fs::remove_file(&snapshot);
                    return Err(e);
                }
            };
            let pasted = p.starts_with(&st.temp);
            let item = Item { stop: Arc::default(), id, name: name.clone(), path: snapshot, source: (!pasted).then(|| p.clone()), meta, status: "ready", result: Value::Null, error: None, screen: None, original: None, output: None, output_screen: None };
            let v = item.serial();
            st.lock().items.push(item);
            emit(app, json!({"type": "imported", "item": v}));
            Ok(Some(v))
        }
        .await;
        match res {
            Ok(Some(v)) => output.push(v),
            Ok(None) => {}
            Err(e) => {
                emit(app, json!({"type": "import-error", "name": name, "error": e}));
                errors.push(json!({"name": name, "error": e}));
            }
        }
    }
    emit(app, json!({"type": "import-complete"}));
    Ok(json!({"items": output, "errors": errors}))
}

#[tauri::command]
async fn import(app: AppHandle, st: State<'_, Arc<Studio>>, paths: Vec<String>) -> R<Value> {
    add_paths(&app, &st, paths.into_iter().take(2000).map(PathBuf::from).collect()).await
}

#[tauri::command]
async fn pick_files(app: AppHandle, st: State<'_, Arc<Studio>>, filters: [String; 3]) -> R<Value> {
    match pick(&app, Some(filters)).await {
        Some(p) => add_paths(&app, &st, p).await,
        None => Ok(json!({"cancelled": true})),
    }
}

#[tauri::command]
async fn pick_folder(app: AppHandle, st: State<'_, Arc<Studio>>) -> R<Value> {
    match pick(&app, None).await {
        Some(p) => add_paths(&app, &st, p).await,
        None => Ok(json!({"cancelled": true})),
    }
}

/// Files copied in Explorer keep their real path, so Save beside still works for them.
#[tauri::command]
async fn paste_files(app: AppHandle, st: State<'_, Arc<Studio>>, names: Vec<String>) -> R<Value> {
    let listed: Vec<PathBuf> = clipboard_win::get_clipboard(clipboard_win::formats::FileList).unwrap_or_default().into_iter().map(PathBuf::from).collect();
    let matches = !names.is_empty() && names.iter().all(|n| listed.iter().any(|p| p.file_name().is_some_and(|f| f.to_string_lossy() == *n)));
    if !matches {
        return Ok(json!({"none": true}));
    }
    add_paths(&app, &st, listed).await
}

#[tauri::command]
fn stash_paste(st: State<'_, Arc<Studio>>, request: tauri::ipc::Request<'_>) -> R<String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("No image data.".into()) };
    let ext = match request.headers().get("x-type").and_then(|v| v.to_str().ok()) {
        Some("image/png") => "png",
        Some("image/jpeg") => "jpg",
        Some("image/webp") => "webp",
        Some("image/gif") => "gif",
        Some("image/bmp") => "bmp",
        _ => return Err("Unsupported clipboard image.".into()),
    };
    let n = {
        let mut inner = st.lock();
        inner.paste_count += 1;
        inner.paste_count
    };
    let path = st.temp.join(format!("Pasted image {n}.{ext}"));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

// ---------- previews ----------

fn screen_scale(meta: &Value, has: bool) -> f64 {
    if !has {
        return 1.0;
    }
    let m = meta["width"].as_f64().unwrap_or(1.0).max(meta["height"].as_f64().unwrap_or(1.0));
    (engine::SCREEN as f64 / m).min(1.0)
}

#[tauri::command]
async fn preview(st: State<'_, Arc<Studio>>, id: String) -> R<Value> {
    let (path, cached, meta) = {
        let inner = st.lock();
        let i = inner.items.iter().find(|i| i.id == id).ok_or("Image was removed.")?;
        (i.path.clone(), i.screen.clone(), i.meta.clone())
    };
    if meta["kind"] == "pdf" {
        // The window's own PDF viewer shows documents; no screen copy needed.
        let url = format!("{IMAGE_BASE}/{id}/original");
        return Ok(json!({"kind": "pdf", "url": url, "full": url, "screenScale": 1}));
    }
    if meta["kind"] == "video" {
        // A still frame always; the player too when the window can play the original.
        if cached.is_none() {
            let temp = st.temp.join(format!("{id}-screen.png"));
            let p = path.clone();
            let s = tauri::async_runtime::spawn_blocking(move || video::poster(&p, engine::SCREEN).ok().and_then(|png| std::fs::write(&temp, png).ok().map(|_| temp)))
                .await
                .map_err(|e| e.to_string())?;
            if let Some(i) = st.lock().items.iter_mut().find(|i| i.id == id) {
                i.screen = Some(s);
            }
        }
        let base = format!("{IMAGE_BASE}/{id}");
        let playable = video::PLAYABLE.contains(&ext_of(&path).as_str());
        return Ok(json!({"kind": "video", "url": playable.then(|| format!("{base}/original")), "poster": format!("{base}/original-screen"), "screenScale": 1}));
    }
    let screen = match cached {
        Some(s) => s,
        None => {
            let temp = st.temp.join(format!("{id}-screen.png"));
            let s = tauri::async_runtime::spawn_blocking(move || -> R<Option<PathBuf>> {
                let b = std::fs::read(&path).map_err(|e| e.to_string())?;
                Ok(match engine::screen_preview(&b)? {
                    Some(png) => {
                        std::fs::write(&temp, png).map_err(|e| e.to_string())?;
                        Some(temp)
                    }
                    None => None,
                })
            })
            .await
            .map_err(|e| e.to_string())??;
            if let Some(i) = st.lock().items.iter_mut().find(|i| i.id == id) {
                i.screen = Some(s.clone());
            }
            s
        }
    };
    let base = format!("{IMAGE_BASE}/{id}");
    Ok(json!({"url": format!("{base}/{}", if screen.is_some() { "original-screen" } else { "original" }), "full": format!("{base}/original"), "screenScale": screen_scale(&meta, screen.is_some())}))
}

/// Resolves an image URL to a file, rendering a PNG for originals the window can't show.
fn resolve_image(st: &Studio, id: &str, kind: &str) -> Option<PathBuf> {
    let (path, original, screen, output, output_screen) = {
        let inner = st.lock();
        let i = inner.items.iter().find(|i| i.id == id)?;
        (i.path.clone(), i.original.clone(), i.screen.clone().flatten(), i.output.clone(), i.output_screen.clone())
    };
    match kind {
        "original-screen" => screen,
        "output-screen" => output_screen,
        "output" => output,
        "original" if BROWSER_READABLE.contains(&ext_of(&path).as_str()) || video::PLAYABLE.contains(&ext_of(&path).as_str()) => Some(path),
        "original" if video::is_video(&path) => None,
        "original" => original.or_else(|| {
            let png = engine::full_preview(&std::fs::read(&path).ok()?).ok()?;
            let dest = st.temp.join(format!("{id}-original.png"));
            std::fs::write(&dest, png).ok()?;
            if let Some(i) = st.lock().items.iter_mut().find(|i| i.id == id) {
                i.original = Some(dest.clone());
            }
            Some(dest)
        }),
        _ => None,
    }
}

fn mime(p: &Path) -> &'static str {
    match ext_of(p).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "mp4" | "m4v" | "mov" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

// ---------- compression ----------

/// PDFs and Photoshop files keep their own format; everything else goes through the image engine.
pub fn compress_any(b: &[u8], o: &Value) -> R<engine::Output> {
    if pdf::is_pdf(b) { pdf::compress(b, o) } else if psd::is_psd(b) { psd::compress(b, o) } else { engine::compress(b, o) }
}

#[tauri::command]
async fn process(app: AppHandle, st: State<'_, Arc<Studio>>, ids: Vec<String>, options: Value) -> R<Value> {
    let st: Arc<Studio> = st.inner().clone();
    {
        let mut inner = st.lock();
        if inner.active {
            return Err("Compression is already running.".into());
        }
        if ids.len() > 2000 || !options.is_object() {
            return Err("Invalid compression request.".into());
        }
        st.cancelled.store(false, Ordering::SeqCst);
        inner.active = true;
    }
    let jobs: Vec<String> = {
        let mut inner = st.lock();
        let mut jobs = vec![];
        for id in &ids {
            if let Some(i) = inner.items.iter_mut().find(|i| &i.id == id) {
                if i.status == "queued" { continue; }
                i.stop = Arc::default();
                i.status = "queued";
                i.result = Value::Null;
                i.error = None;
                jobs.push(id.clone());
            }
        }
        jobs
    };
    for id in &jobs {
        emit_item(&app, &st, id);
    }
    let total = jobs.len();
    let (next, done) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let options = Arc::new(options);
    let worker = || {
        let (app, st, jobs, next, done, options) = (app.clone(), st.clone(), jobs.clone(), next.clone(), done.clone(), options.clone());
        async move {
            loop {
                let n = next.fetch_add(1, Ordering::SeqCst);
                let Some(id) = jobs.get(n).cloned() else { break };
                process_one(&app, &st, &id, &options).await;
                let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                emit_item(&app, &st, &id);
                emit(&app, json!({"type": "progress", "done": d, "total": total}));
                if let Some(w) = window(&app) {
                    let _ = w.set_progress_bar(tauri::window::ProgressBarState { status: Some(tauri::window::ProgressBarStatus::Normal), progress: Some((d * 100 / total.max(1)) as u64) });
                }
            }
        }
    };
    // Two at a time: each encoder already uses several cores.
    tokio::join!(worker(), worker());
    let cancelled = st.cancelled.load(Ordering::SeqCst);
    let done = done.load(Ordering::SeqCst);
    st.lock().active = false;
    if let Some(w) = window(&app) {
        let _ = w.set_progress_bar(tauri::window::ProgressBarState { status: Some(tauri::window::ProgressBarStatus::None), progress: None });
        if !w.is_focused().unwrap_or(true) && total > 1 {
            let _ = w.request_user_attention(Some(tauri::UserAttentionType::Informational));
        }
    }
    emit(&app, json!({"type": "complete", "cancelled": cancelled, "done": done, "total": total}));
    Ok(json!({"cancelled": cancelled, "done": done}))
}

async fn process_one(app: &AppHandle, st: &Arc<Studio>, id: &str, options: &Arc<Value>) {
    let set = |status: &'static str, result: Option<Value>, error: Option<String>, files: Option<(PathBuf, Option<PathBuf>)>| {
        if let Some(i) = st.lock().items.iter_mut().find(|i| i.id == id) {
            i.status = status;
            if let Some(r) = result {
                i.result = r;
            }
            i.error = error;
            if let Some((out, screen)) = files {
                i.output = Some(out);
                i.output_screen = screen;
            }
        }
    };
    let (path, is_video, stop) = match st.lock().items.iter().find(|i| i.id == id) {
        Some(i) => (i.path.clone(), i.meta["kind"] == "video", i.stop.clone()),
        None => return,
    };
    if st.cancelled.load(Ordering::SeqCst) {
        return set("ready", None, None, None);
    }
    set("processing", None, None, None);
    emit_item(app, st, id);
    let opts = options.clone();
    if is_video {
        return process_video(app, st, id, path, &opts["video"], stop, set).await;
    }
    let job = tauri::async_runtime::spawn_blocking(move || std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| compress_any(&b, &opts)));
    // Cancel answers at once; an encode already running finishes in the background and is dropped.
    let r = tokio::select! {
        r = job => r.map_err(|e| e.to_string()).and_then(|r| r),
        _ = stop.wake.notified() => return set("ready", None, None, None),
    };
    if st.cancelled.load(Ordering::SeqCst) {
        return set("ready", None, None, None);
    }
    match r {
        Ok(out) => {
            let ext = out.info["extension"].as_str().unwrap_or("bin").to_string();
            let dest = st.temp.join(format!("{id}.{ext}"));
            let screen = out.screen.as_ref().map(|_| st.temp.join(format!("{id}-output-screen.png")));
            let written = std::fs::write(&dest, &out.buffer).and_then(|_| match (&screen, &out.screen) {
                (Some(p), Some(b)) => std::fs::write(p, b),
                _ => Ok(()),
            });
            if let Err(e) = written {
                return set("error", None, Some(e.to_string()), None);
            }
            let name = st.lock().items.iter().find(|i| i.id == id).map(|i| i.name.clone()).unwrap_or_default();
            let stem = Path::new(&name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let mut result = out.info.clone();
            let base = format!("{IMAGE_BASE}/{id}");
            result["url"] = json!(format!("{base}/{}", if screen.is_some() { "output-screen" } else { "output" }));
            // JPEG XL and Photoshop files are shown through their PNG copy.
            result["full"] = json!(format!("{base}/{}", if screen.is_some() && matches!(ext.as_str(), "jxl" | "psd" | "psb") { "output-screen" } else { "output" }));
            result["screenScale"] = json!(screen_scale(&out.info, screen.is_some()));
            result["filename"] = json!(output_name("-squeezed", &stem, &out.info));
            set("done", Some(result), None, Some((dest, screen)));
        }
        Err(e) => set("error", None, Some(e), None),
    }
}

/// Videos go file to file, never through memory, and report how far along they are.
async fn process_video(app: &AppHandle, st: &Arc<Studio>, id: &str, path: PathBuf, opts: &Value, stop: Arc<Stop>, set: impl Fn(&'static str, Option<Value>, Option<String>, Option<(PathBuf, Option<PathBuf>)>)) {
    let dest = st.temp.join(format!("{id}.mp4"));
    let (a, i, o, d) = (app.clone(), id.to_string(), opts.clone(), dest.clone());
    let r = tauri::async_runtime::spawn_blocking(move || {
        let progress = |p: f64| emit(&a, json!({"type": "item-progress", "id": i, "progress": p}));
        video::transcode(&path, &d, &o, &progress, &stop.flag)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    if st.cancelled.load(Ordering::SeqCst) {
        return set("ready", None, None, None);
    }
    match r {
        Ok(info) => {
            let out = dest.with_extension(info["extension"].as_str().unwrap_or("mp4"));
            let name = st.lock().items.iter().find(|i| i.id == id).map(|i| i.name.clone()).unwrap_or_default();
            let stem = Path::new(&name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let mut result = info.clone();
            let url = format!("{IMAGE_BASE}/{id}/output");
            result["url"] = json!(url);
            result["full"] = json!(url);
            result["screenScale"] = json!(1);
            result["filename"] = json!(output_name("-squeezed", &stem, &info));
            set("done", Some(result), None, Some((out, None)));
        }
        Err(e) => set("error", None, Some(e), None),
    }
}

#[tauri::command]
fn cancel(st: State<'_, Arc<Studio>>) -> Value {
    let inner = st.lock();
    if inner.active {
        st.cancelled.store(true, Ordering::SeqCst);
        for item in &inner.items { item.stop.request(); }
    }
    json!({"ok": true})
}

#[tauri::command]
fn cancel_item(st: State<'_, Arc<Studio>>, id: String) -> R<Value> {
    remove(st, vec![id])
}

#[tauri::command]
fn remove(st: State<'_, Arc<Studio>>, ids: Vec<String>) -> R<Value> {
    let mut inner = st.lock();
    inner.items.retain(|i| {
        if !ids.contains(&i.id) {
            return true;
        }
        i.stop.request();
        for p in [Some(&i.path), i.original.as_ref(), i.screen.as_ref().and_then(|s| s.as_ref()), i.output.as_ref(), i.output_screen.as_ref()].into_iter().flatten() {
            let _ = std::fs::remove_file(p);
        }
        false
    });
    Ok(json!({"ok": true}))
}

// ---------- saving ----------

#[tauri::command]
async fn save(app: AppHandle, st: State<'_, Arc<Studio>>, kind: String, ids: Vec<String>, suffix: Option<String>, sizes: Option<Vec<u32>>, options: Option<Value>) -> R<Value> {
    if !["single", "folder", "zip", "beside"].contains(&kind.as_str()) {
        return Err("Unknown export type.".into());
    }
    let template = suffix.unwrap_or_else(|| "-squeezed".into());
    let mut chosen: Vec<(String, PathBuf, Option<PathBuf>, String, u64)> = {
        let inner = st.lock();
        if inner.active {
            return Err("Wait until processing finishes before exporting.".into());
        }
        ids.iter()
            .filter_map(|id| inner.items.iter().find(|i| &i.id == id))
            .filter_map(|i| {
                let out = i.output.clone()?;
                let ext = i.result["extension"].as_str()?.to_string();
                let stem = Path::new(&i.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                Some((output_name(&template, &stem, &i.result), out, i.source.clone(), ext, i.result["bytes"].as_u64().unwrap_or(0)))
            })
            .collect()
    };
    if chosen.is_empty() {
        return Err("Compress a file before saving.".into());
    }
    // Extra widths are encoded now, from the original, with the same settings.
    let sizes: Vec<u32> = sizes.unwrap_or_default().into_iter().filter(|w| (16..=engine::MAX_DIM).contains(w)).take(8).collect();
    if kind != "single" && !sizes.is_empty() {
        let options = options.filter(Value::is_object).ok_or("Missing settings for extra sizes.")?;
        let jobs: Vec<(String, PathBuf, String, Option<PathBuf>, u64)> = {
            let inner = st.lock();
            ids.iter().filter_map(|id| inner.items.iter().find(|i| &i.id == id)).filter(|i| i.output.is_some() && i.meta["kind"] != "pdf" && i.meta["kind"] != "video" && i.meta["format"] != "psd")
                .map(|i| (i.id.clone(), i.path.clone(), i.name.clone(), i.source.clone(), i.meta["width"].as_u64().unwrap_or(0))).collect()
        };
        for (id, path, name, source, width) in jobs {
            for &w in sizes.iter().filter(|&&w| (w as u64) < width) {
                let mut o = options.clone();
                o["resize"] = json!({"enabled": true, "width": w, "fit": "inside", "kernel": options["resize"]["kernel"].as_str().unwrap_or("lanczos3")});
                o["targetKB"] = Value::Null;
                let path = path.clone();
                let out = tauri::async_runtime::spawn_blocking(move || std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| engine::compress(&b, &o)))
                    .await.map_err(|e| e.to_string())??;
                let stem = Path::new(&name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let t = if template.contains("{w}") { template.clone() } else { format!("{template}-{{w}}w") };
                let ext = out.info["extension"].as_str().unwrap_or("bin").to_string();
                let tmp = st.temp.join(format!("{id}-{w}.{ext}"));
                std::fs::write(&tmp, &out.buffer).map_err(|e| e.to_string())?;
                chosen.push((output_name(&t, &stem, &out.info), tmp, source.clone(), ext, out.buffer.len() as u64));
            }
        }
    }
    let read = |p: &Path| std::fs::read(p).map_err(|e| e.to_string());
    let remember = |p: &PathBuf| st.lock().last_saved = Some(p.clone());
    match kind.as_str() {
        "beside" => {
            let (mut count, mut skipped, mut last) = (0, 0, None);
            for (name, out, source, ..) in &chosen {
                let Some(dir) = source.as_ref().and_then(|s| s.parent()) else {
                    skipped += 1;
                    continue;
                };
                last = Some(copy_unique(dir, name, out)?);
                count += 1;
            }
            let Some(last) = last else {
                return Err(if st.ar() { "الصور الملصقة ليس لها مجلد أصلي. استخدم حفظ في مجلد." } else { "Pasted images have no original folder. Use Save folder." }.into());
            };
            remember(&last);
            Ok(json!({"count": count, "skipped": skipped, "path": last}))
        }
        "folder" => {
            let Some(dir) = pick(&app, None).await.and_then(|v| v.into_iter().next()) else { return Ok(json!({"cancelled": true})) };
            let mut last = None;
            for (name, out, ..) in &chosen {
                last = Some(copy_unique(&dir, name, out)?);
            }
            if let Some(l) = &last {
                remember(l);
            }
            Ok(json!({"count": chosen.len(), "path": dir}))
        }
        _ => {
            let zip = kind == "zip";
            let ext = if zip { "zip".to_string() } else { chosen[0].3.clone() };
            let default = if zip { "Squeeze-Studio-results.zip".to_string() } else { chosen[0].0.clone() };
            if zip && chosen.iter().map(|c| c.4).sum::<u64>() > 128 * 1024 * 1024 {
                return Err("ZIP export is limited to 128 MB. Use Save to folder for larger batches.".into());
            }
            let Some(target) = save_dialog(&app, default, ext).await else { return Ok(json!({"cancelled": true})) };
            if !zip {
                let dir = target.parent().ok_or("Choose a folder.")?;
                let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let saved = copy_unique(dir, &name, &chosen[0].1)?;
                remember(&saved);
                return Ok(json!({"count": 1, "path": saved}));
            }
            let content = {
                use std::io::Write;
                let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
                let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
                let mut names = std::collections::HashSet::new();
                for (name, out, ..) in &chosen {
                    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
                    let mut unique = name.clone();
                    let mut n = 1;
                    while !names.insert(unique.to_lowercase()) {
                        unique = format!("{stem} ({n}).{ext}");
                        n += 1;
                    }
                    w.start_file(unique, opts).map_err(|e| e.to_string())?;
                    w.write_all(&read(out)?).map_err(|e| e.to_string())?;
                }
                w.finish().map_err(|e| e.to_string())?.into_inner()
            };
            let dir = target.parent().ok_or("Choose a folder.")?;
            let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let saved = write_unique(dir, &name, &content)?;
            remember(&saved);
            Ok(json!({"count": chosen.len(), "path": saved}))
        }
    }
}

#[tauri::command]
fn reveal(st: State<'_, Arc<Studio>>, path: Option<String>) -> Value {
    // A watched file's own path, or the last thing saved here.
    if let Some(p) = path.map(PathBuf::from).filter(|p| p.is_file()).or_else(|| st.lock().last_saved.clone()) {
        let _ = std::process::Command::new("explorer").arg("/select,").arg(p).spawn();
    }
    json!({"ok": true})
}

// ---------- watch folder and Explorer menu ----------

/// Compresses every new image that lands in a folder, into a "Squeezed" folder inside it.
#[tauri::command]
async fn watch(app: AppHandle, st: State<'_, Arc<Studio>>, options: Option<Value>, stop: Option<bool>) -> R<Value> {
    if let Some(flag) = st.lock().watching.take() {
        flag.store(true, Ordering::SeqCst);
    }
    if stop.unwrap_or(false) {
        return Ok(json!({"watching": false}));
    }
    let options = options.filter(Value::is_object).ok_or("Missing settings.")?;
    let Some(dir) = pick(&app, None).await.and_then(|v| v.into_iter().next()) else { return Ok(json!({"cancelled": true})) };
    let flag = Arc::new(AtomicBool::new(false));
    st.lock().watching = Some(flag.clone());
    let (app2, dir2) = (app.clone(), dir.clone());
    std::thread::spawn(move || cli::watch_loop(&dir2, &options, &flag, |event| emit(&app2, event)));
    Ok(json!({"watching": true, "path": dir}))
}

#[tauri::command]
fn shell_menu(st: State<'_, Arc<Studio>>, enable: bool) -> R<Value> {
    cli::set_shell_menu(enable, st.ar())?;
    Ok(json!({"enabled": cli::shell_menu_installed()}))
}

// ---------- window and preferences ----------

#[tauri::command]
fn ready(app: AppHandle) -> Value {
    if let Some(w) = window(&app) {
        let _ = w.show();
        let _ = w.set_focus();
    }
    json!({"ok": true})
}

// ---------- updates: only when the user clicks Check for updates ----------

const RELEASES_PAGE: &str = "https://github.com/eslamoustafa/squeeze-studio/releases/latest";
const RELEASES_API: &str = "https://api.github.com/repos/eslamoustafa/squeeze-studio/releases/latest";

/// True when `latest` is a higher dotted version than `current` (3.10.0 > 3.9.1).
fn is_newer(latest: &str, current: &str) -> bool {
    // "4.0.0-beta.1" counts as 4.0.0, and comes before 4.0.0 itself.
    let parts = |s: &str| s.split('-').next().unwrap_or("").split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (l, c) = (parts(latest), parts(current));
    l > c || (l == c && current.contains('-') && !latest.contains('-'))
}

/// Reads the latest release's version number from GitHub. Nothing is downloaded or run.
#[tauri::command]
async fn check_update(app: AppHandle) -> R<Value> {
    let current = app.package_info().version.to_string();
    let agent = format!("SqueezeStudio/{current}");
    let latest = tauri::async_runtime::spawn_blocking(move || -> R<String> {
        use std::io::Read;
        let res = ureq::get(RELEASES_API).set("User-Agent", &agent).set("Accept", "application/vnd.github+json").timeout(std::time::Duration::from_secs(10)).call().map_err(|e| e.to_string())?;
        let body: Value = serde_json::from_reader(res.into_reader().take(1 << 20)).map_err(|e| e.to_string())?;
        let tag = body["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string();
        // Only a plain version number is ever shown in the interface.
        if tag.is_empty() || tag.len() > 20 || !tag.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return Err("No usable release found".into());
        }
        Ok(tag)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(json!({"current": current, "newer": is_newer(&latest, &current), "latest": latest}))
}

/// Opens the releases page in the default browser; the address is fixed here, never taken from the network.
#[tauri::command]
fn open_releases() -> Value {
    let _ = std::process::Command::new("explorer").arg(RELEASES_PAGE).spawn();
    json!({"ok": true})
}

#[cfg(test)]
mod update_tests {
    #[test]
    fn beta_versions() {
        assert!(super::is_newer("4.0.0", "4.0.0-beta.1"));
        assert!(!super::is_newer("3.4.0", "4.0.0-beta.1"));
        assert!(!super::is_newer("4.0.0-beta.1", "4.0.0"));
    }

    #[test]
    fn compares_versions_numerically() {
        assert!(super::is_newer("3.3.0", "3.2.2"));
        assert!(super::is_newer("3.10.0", "3.9.9"));
        assert!(super::is_newer("4.0", "3.99.99"));
        assert!(!super::is_newer("3.3.0", "3.3.0"));
        assert!(!super::is_newer("3.2.9", "3.3.0"));
    }
}

/// Interface languages, as in ui/app.js.
const LANGUAGES: &[&str] = &["en", "ar", "es", "fr", "de", "pt", "it", "ru", "tr", "zh", "ja", "ko", "hi", "id", "fa"];

fn theme_of(t: &str) -> Option<tauri::Theme> {
    match t {
        "dark" | "amoled" => Some(tauri::Theme::Dark),
        "light" => Some(tauri::Theme::Light),
        _ => None,
    }
}
fn solid(dark: bool) -> tauri::window::Color {
    if dark { tauri::window::Color(0x1e, 0x1e, 0x20, 255) } else { tauri::window::Color(0xec, 0xec, 0xee, 255) }
}

#[tauri::command]
fn appearance(app: AppHandle, st: State<'_, Arc<Studio>>, theme: String) -> R<Value> {
    let t = theme_of(&theme).ok_or("Unknown theme.")?;
    if let Some(w) = window(&app) {
        let _ = w.set_theme(Some(t));
        if !st.mica {
            let _ = w.set_background_color(Some(solid(t == tauri::Theme::Dark)));
        }
    }
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn bootstrap(app: AppHandle, st: State<'_, Arc<Studio>>) -> Value {
    let inner = st.lock();
    json!({"prefs": inner.prefs, "hevc": video::has_hevc(), "formats": engine::formats(), "version": app.package_info().version.to_string(), "portable": true, "shellMenu": cli::shell_menu_installed(), "items": inner.items.iter().map(Item::serial).collect::<Vec<_>>()})
}

#[tauri::command]
fn preferences(st: State<'_, Arc<Studio>>, prefs: Value) -> Value {
    let mut inner = st.lock();
    if let Some(l) = prefs["language"].as_str().filter(|l| LANGUAGES.contains(l)) {
        inner.prefs["language"] = json!(l);
    }
    if let Some(t) = prefs["theme"].as_str().filter(|t| ["system", "light", "dark", "amoled"].contains(t)) {
        inner.prefs["theme"] = json!(t);
    }
    if let Some(a) = prefs["accent"].as_str().filter(|a| ["green", "blue", "violet", "pink", "orange", "teal", "graphite"].contains(a)) {
        inner.prefs["accent"] = json!(a);
    }
    for key in ["reduceMotion", "autoCompress"] {
        if let Some(b) = prefs[key].as_bool() {
            inner.prefs[key] = json!(b);
        }
    }
    if prefs["settings"].is_object() {
        inner.prefs["settings"] = prefs["settings"].clone();
    }
    if prefs["lastOptions"].is_object() {
        inner.prefs["lastOptions"] = prefs["lastOptions"].clone();
    }
    if let Some(p) = prefs["presets"].as_array() {
        inner.prefs["presets"] = json!(p.iter().take(30).collect::<Vec<_>>());
    }
    match std::fs::write(&inner.pref_path, serde_json::to_string_pretty(&inner.prefs).unwrap_or_default()) {
        Ok(_) => json!({"ok": true}),
        Err(e) => json!({"error": format!("Preferences could not be saved: {e}")}),
    }
}

/// Settings live beside the EXE (portable); fall back to app data when that folder is read-only.
pub fn pref_path() -> PathBuf {
    let name = "squeeze-studio.settings.json";
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        let probe = dir.join(".squeeze-write-test");
        if std::fs::write(&probe, b"").is_ok() {
            let _ = std::fs::remove_file(probe);
            return dir.join(name);
        }
    }
    let dir = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("app.squeezestudio.desktop");
    let _ = std::fs::create_dir_all(&dir);
    dir.join(name)
}

fn serve_range(f: &Path, range: &str) -> Result<tauri::http::Response<Vec<u8>>, tauri::http::Error> {
    use std::io::{Read, Seek, SeekFrom};
    let len = std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
    let (a, b) = range.trim_start_matches("bytes=").split_once('-').unwrap_or(("0", ""));
    let start: u64 = a.parse().unwrap_or(0);
    let end = b.parse::<u64>().unwrap_or(u64::MAX).min(len.saturating_sub(1)).min(start + 4 * 1024 * 1024 - 1);
    let mut body = vec![];
    let read = std::fs::File::open(f).and_then(|mut file| {
        file.seek(SeekFrom::Start(start))?;
        file.take(end + 1 - start).read_to_end(&mut body)
    });
    if start >= len || read.is_err() {
        return tauri::http::Response::builder().status(416).header("content-range", format!("bytes */{len}")).body(vec![]);
    }
    tauri::http::Response::builder().status(206).header("content-type", mime(f)).header("accept-ranges", "bytes")
        .header("content-range", format!("bytes {start}-{end}/{len}")).header("cache-control", "no-store").body(body)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("compress") {
        std::process::exit(cli::run(&args[1..]));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("squeeze", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            std::thread::spawn(move || {
                let st = app.state::<Arc<Studio>>();
                let mut parts = path.trim_start_matches('/').splitn(2, '/');
                let (id, kind) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                let file = resolve_image(&st, id, kind);
                let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);
                let res = match (file, range) {
                    // Video players ask for pieces; answer at most 4 MB at a time.
                    (Some(f), Some(r)) => serve_range(&f, &r),
                    (Some(f), None) => match std::fs::read(&f) {
                        Ok(body) => tauri::http::Response::builder().header("content-type", mime(&f)).header("accept-ranges", "bytes").header("cache-control", "no-store").body(body),
                        Err(_) => tauri::http::Response::builder().status(404).body(b"Not found".to_vec()),
                    },
                    _ => tauri::http::Response::builder().status(404).body(b"Not found".to_vec()),
                };
                responder.respond(res.expect("valid response"));
            });
        })
        .invoke_handler(tauri::generate_handler![ready, appearance, bootstrap, pick_files, pick_folder, import, paste_files, stash_paste, preview, process, cancel, cancel_item, remove, save, preferences, reveal, watch, shell_menu, check_update, open_releases])
        .setup(|app| {
            let handle = app.handle().clone();
            let temp = std::env::temp_dir().join(format!("squeeze-studio-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&temp)?;
            let pref_path = pref_path();
            let prefs: Value = std::fs::read_to_string(&pref_path).ok().and_then(|s| serde_json::from_str(&s).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}));
            let mica = windows_version::OsVersion::current().build >= 22000 && !std::env::args().any(|a| a == "--no-mica");
            let theme = prefs["theme"].as_str().unwrap_or("").to_string();
            let lang = prefs["language"].as_str().filter(|l| LANGUAGES.contains(l)).unwrap_or("en");
            let boot = json!({"theme": theme, "language": lang, "mica": mica, "accent": prefs["accent"], "reduceMotion": prefs["reduceMotion"]});
            let bridge = include_str!("bridge.js").replace("__BOOT__", &boot.to_string());
            app.manage(Arc::new(Studio { inner: Mutex::new(Inner { prefs, pref_path, ..Default::default() }), temp, mica, cancelled: AtomicBool::new(false) }));

            let mut b = tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::App("index.html".into()))
                .title("Squeeze Studio")
                .inner_size(1440.0, 900.0)
                .min_inner_size(1024.0, 680.0)
                .center()
                .visible(false)
                .decorations(false)
                .initialization_script(&bridge)
                .theme(theme_of(&theme));
            if mica {
                b = b.transparent(true).effects(tauri::utils::config::WindowEffectsConfig { effects: vec![tauri::window::Effect::Mica], ..Default::default() });
            } else {
                b = b.background_color(solid(theme == "dark"));
            }
            b.build()?;
            // Show anyway if the page never reports ready.
            let late = handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
                if let Some(w) = window(&late) {
                    if !w.is_visible().unwrap_or(true) {
                        let _ = w.show();
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                let app = w.app_handle().clone();
                let st = app.state::<Arc<Studio>>();
                if !st.lock().active {
                    return;
                }
                api.prevent_close();
                let ar = st.ar();
                let (msg, keep, close) = if ar { ("لسه بنضغط الملفات. إغلاق البرنامج؟", "متابعة الضغط", "إغلاق البرنامج") } else { ("Files are still processing. Close the app?", "Keep processing", "Close app") };
                std::thread::spawn(move || {
                    use tauri_plugin_dialog::{MessageDialogButtons, MessageDialogKind};
                    let keep_going = app.dialog().message(msg).kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::OkCancelCustom(keep.into(), close.into())).blocking_show();
                    if !keep_going {
                        if let Some(w) = window(&app) {
                            let _ = w.destroy();
                        }
                    }
                });
            }
        })
        .build(tauri::generate_context!())
        .expect("Squeeze Studio failed to start")
        .run(|app, e| {
            if let tauri::RunEvent::Exit = e {
                let _ = std::fs::remove_dir_all(&app.state::<Arc<Studio>>().temp);
            }
        });
}
