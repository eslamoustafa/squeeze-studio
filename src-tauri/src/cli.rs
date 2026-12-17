//! Command line, watch folder and the Explorer right-click menu: the same engine without the window.
use crate::{compress_any, ext_of, move_unique, output_name, pref_path, video, write_unique, VALID};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const NO_WINDOW: u32 = 0x0800_0000;

const HELP: &str = "Squeeze Studio command line

  SqueezeStudio.exe compress [options] <files or folders>

Options
  --preset NAME     balanced, quality, small, lossless, web, looks-same, last (default: last used in the app)
  --format ID       webp, jpeg, avif, png, jpeg-native, png-native, bmp, svg
  --quality N       1-100
  --width N         fit inside this width, never enlarging
  --height N        fit inside this height, never enlarging
  --target-kb N     highest quality that fits in N kilobytes
  --metadata MODE   strip (default), nogps, keep
  --out DIR         save here instead of next to each original
  --name TEMPLATE   file name; tokens {name} {w} {h} {q} {format} (default: -squeezed)

Videos (MP4, MOV, MKV, WebM, AVI, WMV, MTS...) become MP4 (H.264 + AAC). They use --preset
(balanced, quality, small, web), --height N as the largest short side, --target-kb N as a size to fit,
and --audio aac128|aac96|none.

Originals are never overwritten. Exit code 1 means at least one file failed.
In PowerShell, end the line with | Out-Host to wait for the output.";

fn preset(name: &str) -> Option<Value> {
    Some(match name {
        "balanced" => json!({"format": "webp", "quality": 82}),
        "quality" => json!({"format": "webp", "quality": 94, "subsampling": "444"}),
        "small" => json!({"format": "avif", "quality": 60}),
        "lossless" => json!({"format": "webp", "quality": 100, "lossless": true}),
        "web" => json!({"format": "webp", "quality": 80, "resize": {"enabled": true, "width": 1920, "height": 1920, "fit": "inside"}}),
        "looks-same" => json!({"format": "webp", "quality": 82, "targetSimilarity": 0.995}),
        _ => return None,
    })
}

fn last_options() -> Option<Value> {
    let prefs: Value = serde_json::from_str(&std::fs::read_to_string(pref_path()).ok()?).ok()?;
    Some(prefs["lastOptions"].clone()).filter(Value::is_object)
}

/// Turns arguments into engine options, paths and an output folder.
pub fn parse(args: &[String]) -> Result<(Value, Vec<PathBuf>, Option<PathBuf>, String), String> {
    let mut o = last_options().unwrap_or_else(|| preset("balanced").unwrap());
    let (mut paths, mut out, mut name) = (vec![], None, "-squeezed".to_string());
    let mut vid = o["video"].clone();
    if !vid.is_object() || args.windows(2).any(|a| a[0] == "--preset" && a[1] != "last") {
        vid = json!({});
    }
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if !a.starts_with("--") {
            paths.push(PathBuf::from(a));
            continue;
        }
        if a == "--help" {
            return Err(HELP.into());
        }
        let v = it.next().ok_or(format!("{a} needs a value."))?;
        let n = || v.parse::<f64>().map_err(|_| format!("{a} needs a number."));
        match a.as_str() {
            "--preset" if v == "last" => {}
            "--preset" => {
                o = preset(v).ok_or(format!("Unknown preset {v}."))?;
                vid["preset"] = json!(if v == "lossless" || v == "looks-same" { "quality" } else { v.as_str() });
            }
            "--format" => o["format"] = json!(v),
            "--quality" => {
                o["quality"] = json!(n()?);
                vid["quality"] = json!(n()?);
            }
            "--width" | "--height" => {
                o["resize"]["enabled"] = json!(true);
                o["resize"]["fit"] = json!("inside");
                o["resize"][&a[2..]] = json!(n()?);
                if a == "--height" {
                    vid["maxHeight"] = json!(n()?);
                }
            }
            "--audio" if ["aac128", "aac96", "none"].contains(&v.as_str()) => vid["audio"] = json!(v),
            "--target-kb" => {
                o["targetKB"] = json!(n()?);
                vid["preset"] = json!("size");
                vid["targetMB"] = json!(n()? / 1000.0);
            }
            "--metadata" if ["strip", "nogps", "keep"].contains(&v.as_str()) => o["metadata"] = json!(v),
            "--out" => out = Some(PathBuf::from(v)),
            "--name" => name = v.clone(),
            _ => return Err(format!("Unknown option {a} {v}.\n\n{HELP}")),
        }
    }
    if paths.is_empty() {
        return Err(HELP.into());
    }
    o["video"] = vid;
    Ok((o, paths, out, name))
}

/// Folders expand to the images directly inside them.
fn expand(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths.into_iter().flat_map(|p| if p.is_dir() { std::fs::read_dir(&p).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect()).unwrap_or_default() } else { vec![p] })
        .filter(|p| VALID.contains(&ext_of(p).as_str())).collect()
}

/// Compresses one file and saves it with exclusive creation. Returns the new path and the result info.
pub fn squeeze(path: &Path, o: &Value, dest: &Path, template: &str) -> Result<(PathBuf, Value), String> {
    if video::is_video(path) {
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        // Written under a hidden name first, so a half-made file never looks finished.
        let tmp = dest.join(format!(".{}.squeezing.mp4", uuid::Uuid::new_v4()));
        let info = video::transcode(path, &tmp, &o["video"], &|_| {}, &AtomicBool::new(false))?;
        let made = tmp.with_extension(info["extension"].as_str().unwrap_or("mp4"));
        return Ok((move_unique(dest, &output_name(template, &stem, &info), &made)?, info));
    }
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let out = compress_any(&b, o)?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let saved = write_unique(dest, &output_name(template, &stem, &out.info), &out.buffer)?;
    Ok((saved, out.info))
}

pub fn run(args: &[String]) -> i32 {
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // A window app has no console: use the pipe it was given, or borrow the terminal's console.
    let piped = std_valid();
    let console = piped || (unsafe { AttachConsole(ATTACH_PARENT_PROCESS).is_ok() } && reconnect_output());
    let (o, paths, out, name) = match parse(args) {
        Ok(v) => v,
        Err(msg) => {
            report(console, &msg, !msg.starts_with("Squeeze Studio command line"));
            return 2;
        }
    };
    let files = expand(paths);
    let (mut lines, mut failed, mut saved) = (vec![], 0, 0i64);
    for f in &files {
        let dest = out.clone().or_else(|| f.parent().map(Path::to_path_buf)).unwrap_or_default();
        match squeeze(f, &o, &dest, &name) {
            Ok((p, info)) => {
                saved += info["originalBytes"].as_i64().unwrap_or(0) - info["bytes"].as_i64().unwrap_or(0);
                lines.push(format!("{}  {} -> {}  ({}% smaller)", p.display(), kb(info["originalBytes"].as_i64()), kb(info["bytes"].as_i64()), info["savings"]));
            }
            Err(e) => {
                failed += 1;
                lines.push(format!("FAILED {}: {e}", f.display()));
            }
        }
        if console {
            println!("{}", lines.last().unwrap());
        }
    }
    let summary = format!("{} of {} files compressed, {} saved.", files.len() - failed, files.len(), kb(Some(saved)));
    if console {
        println!("{summary}");
    } else if failed > 0 || files.is_empty() {
        report(false, &format!("{summary}\n\n{}", lines.join("\n")), true);
    }
    (failed > 0 || files.is_empty()) as i32
}

fn std_valid() -> bool {
    use windows::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
    unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }.is_ok_and(|h| !h.is_invalid() && !h.0.is_null())
}

/// Points the output handles at the borrowed console.
fn reconnect_output() -> bool {
    use std::os::windows::io::IntoRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{SetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
    for which in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        let Ok(f) = std::fs::OpenOptions::new().write(true).open("CONOUT$") else { return false };
        let _ = unsafe { SetStdHandle(which, HANDLE(f.into_raw_handle())) };
    }
    true
}

fn kb(n: Option<i64>) -> String {
    let n = n.unwrap_or(0) as f64;
    if n.abs() >= 1_048_576.0 { format!("{:.1} MB", n / 1_048_576.0) } else { format!("{:.0} KB", n / 1024.0) }
}

/// Prints to the terminal, or shows a message box when started from Explorer.
fn report(console: bool, msg: &str, error: bool) {
    if console {
        if error { eprintln!("{msg}") } else { println!("{msg}") }
        return;
    }
    use windows::core::HSTRING;
    use windows::Win32::UI::Controls::{TaskDialog, TDCBF_OK_BUTTON, TD_ERROR_ICON, TD_INFORMATION_ICON};
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION};
    // Started from Explorer, no window exists yet: declare DPI awareness so the box isn't drawn blurry,
    // and use the task dialog (first line as the heading, the rest below) instead of the old message box.
    let (head, body) = msg.trim_end().split_once('\n').map(|(h, b)| (h, b.trim_start())).unwrap_or((msg.trim_end(), ""));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let icon = if error { TD_ERROR_ICON } else { TD_INFORMATION_ICON };
        if TaskDialog(None, None, &HSTRING::from("Squeeze Studio"), &HSTRING::from(head), &HSTRING::from(body), TDCBF_OK_BUTTON, icon, None).is_err() {
            MessageBoxW(None, &HSTRING::from(msg), &HSTRING::from("Squeeze Studio"), if error { MB_ICONERROR } else { MB_ICONINFORMATION });
        }
    }
}

/// Polls a folder and compresses each new image once it has stopped growing.
pub fn watch_loop(dir: &Path, o: &Value, stop: &AtomicBool, emit: impl Fn(Value)) {
    let dest = dir.join("Squeezed");
    let template = o["filename"].as_str().unwrap_or("-squeezed").to_string();
    let scan = || -> HashMap<PathBuf, u64> {
        std::fs::read_dir(dir).map(|d| d.flatten().filter(|e| e.path().is_file() && VALID.contains(&ext_of(&e.path()).as_str())).map(|e| (e.path(), e.metadata().map(|m| m.len()).unwrap_or(0))).collect()).unwrap_or_default()
    };
    // Files already there are left alone; only new arrivals are squeezed.
    let mut done: std::collections::HashSet<PathBuf> = scan().into_keys().collect();
    let mut sizes: HashMap<PathBuf, u64> = HashMap::new();
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        for (p, len) in scan() {
            if done.contains(&p) {
                continue;
            }
            if sizes.insert(p.clone(), len) != Some(len) || len == 0 {
                continue; // still being written
            }
            done.insert(p.clone());
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let res = std::fs::create_dir_all(&dest).map_err(|e| e.to_string()).and_then(|_| squeeze(&p, o, &dest, &template));
            emit(match res {
                Ok((saved, info)) => json!({"type": "watched", "name": name, "path": saved, "bytes": info["bytes"], "originalBytes": info["originalBytes"]}),
                Err(e) => json!({"type": "watched", "name": name, "error": e}),
            });
        }
    }
}

// ---------- Explorer menu (per user, no admin rights) ----------

const MENU_TYPES: &[&str] = &[".jpg", ".jpeg", ".png", ".webp", ".avif", ".heic", ".heif", ".gif", ".bmp", ".tif", ".tiff", ".jxl", ".svg", ".pdf", ".psd", ".psb", ".jxr", ".ico", ".tga", ".dng", ".cr2", ".cr3", ".nef", ".arw", ".raf", ".orf", ".rw2"];

fn menu_keys() -> Vec<String> {
    MENU_TYPES.iter().map(|t| t.to_string()).chain(video::EXTS.iter().map(|e| format!(".{e}"))).map(|t| format!(r"HKEY_CURRENT_USER\Software\Classes\SystemFileAssociations\{t}\shell\SqueezeStudio")).chain([r"HKEY_CURRENT_USER\Software\Classes\Directory\shell\SqueezeStudio".to_string()]).collect()
}

/// The .reg text that adds (or removes) the menu entry for every supported file type and for folders.
pub fn menu_reg(enable: bool, exe: &Path, arabic: bool) -> String {
    let q = |s: &str| s.replace('\\', r"\\").replace('"', "\\\"");
    let exe = q(&exe.to_string_lossy());
    let label = if arabic { "اضغط بـ Squeeze Studio" } else { "Compress with Squeeze Studio" };
    let mut r = String::from("Windows Registry Editor Version 5.00\r\n");
    for k in menu_keys() {
        if enable {
            r += &format!("\r\n[{k}]\r\n@=\"{label}\"\r\n\"Icon\"=\"\\\"{exe}\\\",0\"\r\n\r\n[{k}\\command]\r\n@=\"\\\"{exe}\\\" compress \\\"%1\\\"\"\r\n");
        } else {
            r += &format!("\r\n[-{k}]\r\n");
        }
    }
    r
}

pub fn set_shell_menu(enable: bool, arabic: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let file = std::env::temp_dir().join(format!("squeeze-menu-{}.reg", std::process::id()));
    // reg.exe reads UTF-16 with a byte order mark, which keeps Arabic labels intact.
    let bytes: Vec<u8> = [0xFF, 0xFE].into_iter().chain(menu_reg(enable, &exe, arabic).encode_utf16().flat_map(u16::to_le_bytes)).collect();
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    let status = std::process::Command::new("reg").arg("import").arg(&file).creation_flags(NO_WINDOW).output();
    let _ = std::fs::remove_file(&file);
    match status {
        Ok(s) if s.status.success() => Ok(()),
        Ok(s) => Err(String::from_utf8_lossy(&s.stderr).trim().to_string()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn shell_menu_installed() -> bool {
    let key = menu_keys()[0].replace("HKEY_CURRENT_USER", "HKCU");
    std::process::Command::new("reg").args(["query", &key]).creation_flags(NO_WINDOW).output().is_ok_and(|o| o.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_become_engine_options() {
        let a: Vec<String> = ["--preset", "web", "--quality", "70", "--metadata", "nogps", "--out", "C:\\o", "a.jpg"].map(String::from).to_vec();
        let (o, paths, out, _) = parse(&a).unwrap();
        assert_eq!((o["format"].as_str(), o["quality"].as_f64(), o["metadata"].as_str()), (Some("webp"), Some(70.0), Some("nogps")));
        assert_eq!(o["resize"]["width"], 1920);
        assert_eq!((paths.len(), out), (1, Some(PathBuf::from("C:\\o"))));
        assert!(parse(&["--format".into()]).is_err());
        assert!(parse(&["--preset".into(), "nope".into(), "x.png".into()]).is_err());
    }

    #[test]
    fn command_line_writes_beside_the_original() {
        let dir = std::env::temp_dir().join(format!("squeeze-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbaImage::from_fn(64, 64, |x, y| image::Rgba([x as u8 * 4, y as u8 * 4, 90, 255]));
        img.save(dir.join("photo.png")).unwrap();
        let (o, paths, out, name) = parse(&["--format".into(), "jpeg".into(), "--name".into(), "{name}-{w}w".into(), dir.to_string_lossy().into()]).unwrap();
        for f in expand(paths) {
            squeeze(&f, &o, out.as_deref().unwrap_or(&dir), &name).unwrap();
        }
        assert!(dir.join("photo-64w.jpg").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn menu_registry_text_quotes_paths() {
        let r = menu_reg(true, Path::new(r"C:\Apps\SqueezeStudio.exe"), false);
        assert!(r.contains(r#"@="\"C:\\Apps\\SqueezeStudio.exe\" compress \"%1\"""#));
        assert!(r.contains(r"\SystemFileAssociations\.heic\shell\SqueezeStudio]"));
        for ext in video::EXTS { assert!(r.contains(&format!(r"\SystemFileAssociations\.{ext}\shell\SqueezeStudio]"))); }
        assert!(menu_reg(false, Path::new("x"), false).contains(r"[-HKEY_CURRENT_USER\Software\Classes\Directory\shell\SqueezeStudio]"));
    }

    #[test]
    fn watch_squeezes_only_new_files() {
        let dir = std::env::temp_dir().join(format!("squeeze-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbaImage::from_pixel(32, 32, image::Rgba([10, 200, 30, 255]));
        img.save(dir.join("old.png")).unwrap();
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let events = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let (d, s, ev) = (dir.clone(), stop.clone(), events.clone());
        let t = std::thread::spawn(move || watch_loop(&d, &json!({"format": "webp"}), &s, |e| ev.lock().unwrap().push(e)));
        std::thread::sleep(std::time::Duration::from_millis(500));
        img.save(dir.join("new.png")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(4000));
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        let ev = events.lock().unwrap();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert_eq!(ev[0]["name"], "new.png");
        assert!(dir.join("Squeezed").join("new-squeezed.webp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
