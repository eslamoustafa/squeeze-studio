<p align="center"><img src="ui/icon.png" width="96" alt="Squeeze Studio icon"></p>

<h1 align="center">Squeeze Studio</h1>

<p align="center">Compress images, PDFs, Photoshop files and videos offline.<br>A fast, private, offline compressor for Windows, in 15 languages.</p>

<p align="center"><a href="../../releases/latest/download/SqueezeStudio.exe"><b>Download stable 3.4.0</b></a> · <a href="../../releases/tag/v4.0.0-beta.3">Try the video beta</a> · Windows 10 and 11</p>

![Squeeze Studio comparing an original photo with its compressed version](docs/screenshots/compare-dark.png)

**Squeeze Studio is a free, open-source app for Windows that makes your files smaller while keeping them looking the same.** Drop in photos, screenshots, PDFs, Photoshop documents or videos, and each one is compressed the moment it arrives. You compare the original and the result side by side before you save anything, and your originals are never changed.

Everything happens on your own computer. Nothing is uploaded, there's no account, and it works without an internet connection. Run the portable EXE directly. No installation is needed.

## What it does

### Video (beta)

[4.0.0-beta.3](../../releases/tag/v4.0.0-beta.3) is for testing. Keep the beta in a separate folder to give it its own settings. For everyday use, choose [stable 3.4.0](../../releases/latest).

- Add MP4, M4V, MOV, 3GP, 3G2, MKV, WebM, AVI, WMV, ASF, MTS, M2TS or TS files that Windows Media Foundation can decode. HEVC, VP9 and AV1 input may need Microsoft Store extensions.
- Save as MP4 with H.264 and AAC. Hardware acceleration is on by default. On PCs with an HEVC hardware encoder you can choose H.265 for smaller files. Some browsers cannot play HEVC.
- Balanced limits the short side to 1080 pixels. Choose High quality to keep 4K, adjust quality yourself, or try an 8, 25, 50 MB or custom target. Size targets are estimates.
- In More options, enter start and end times in seconds, rotate 90°, cap frame rate or remove sound. Settings apply to the videos you recompress. Compare the two players before saving.
- Follow each file’s progress or remove one from the queue to cancel just that file. If compression would make a file larger, the original is normally kept. Explicit edits and HEVC output can produce a larger copy.
- Windows can misread the frame rate of some MKVs from OBS or FFmpeg. The app refuses those files to avoid dropping frames. Remux to MP4 first. HDR video becomes SDR and may look less vivid.

### Images

Squeeze Studio uses the same compression engines as Google's [Squoosh](https://squoosh.app) (MozJPEG, WebP, AVIF, OxiPNG), plus JPEG XL, compiled natively in Rust so they run fast on your PC.

- **Pick where the image is going** and the right settings come with it:

  | Preset | What you get |
  |---|---|
  | Balanced | WebP, quality 82. A good default for almost anything |
  | High quality | WebP, quality 94, full colour detail |
  | Smallest file | AVIF, quality 60 |
  | Lossless | WebP lossless, every pixel identical |
  | Looks the same | The lowest quality that still scores 99.5% similar, picked image by image |
  | Under 1 MB | The highest quality that fits in 1 MB |
  | Web | WebP, up to 1920 px wide |
  | Portfolio | WebP, quality 90, up to 2560 px |
  | Behance | JPEG, quality 90, 1400 px wide |
  | Dribbble | JPEG, quality 90, up to 1600 × 1200 |
  | Instagram | JPEG, quality 90, up to 1080 × 1350 |

  Presets only ever shrink images, never enlarge them, and you can save your own.
- **A similarity score** tells you how close the result is to the original, so you know whether anyone could see the difference.
- **JPEG XL** gives the smallest files of all. A JPEG can also be repacked into JPEG XL losslessly: about 20% smaller, and the exact original JPEG can be rebuilt from it bit for bit.
- **Full control when you want it:** resize, rotate and flip, a target file size, colour reduction, grayscale, chroma subsampling, and every codec's advanced options.
- **Camera data, your choice:** remove it all (the default), keep it, or keep everything except the GPS location. Photos are always turned the right way up.
- **Animations and vectors stay what they are:** GIF and WebP animations become animated WebP, and SVG files are optimized but stay vector.

### PDFs

Heavy PDFs are almost always heavy because of the photos inside them. Squeeze Studio recompresses only those photos and leaves everything else exactly as it was.

- **Text stays text.** Text, fonts and drawings are never touched or turned into pictures, so the text stays sharp, selectable and searchable.
- **Photos are shrunk to the resolution you choose,** from 300 ppi for print down to 100 ppi for screens. Logos and flat graphics stay lossless so they never blur.
- **Presets:** Balanced, High quality, Smallest file, or Keep images as they are (which only cleans up and repacks the file). You can also set image quality, black-and-white images and removal of hidden data yourself.
- **Compare before saving:** the original and the compressed PDF open side by side, and you can scroll through both.
- **Safe:** if a PDF wouldn't get smaller, the original is kept, and password-protected PDFs are left alone.

Results on real files, with the Balanced preset:

| PDF | Before | After |
|---|---|---|
| A CV with photos | 8.5 MB | 0.5 MB |
| A company profile | 32.5 MB | 4.5 MB |
| A brand book | 60.8 MB | 18.8 MB |
| A design book | 78.7 MB | 25.6 MB |

The text on every page was checked before and after: it was identical in every file. The largest took about 2 seconds.

### Photoshop files (PSD and PSB)

Photoshop files grow over time, partly because of a hidden "document history" list that copy-pasting between files keeps adding to. Squeeze Studio clears that list and stores the layers with Photoshop's own lossless ZIP compression.

- **Not a single layer changes.** Layers, text, masks and effects stay exactly as they are, and the file opens in Photoshop as before.
- **Checked pixel by pixel:** after shrinking, every pixel is compared with the original, and if anything differs the original is kept.
- **8, 16 and 32-bit documents.** Typical layered files come out 20 to 50% smaller, and 16-bit files saved without compression often shrink by 80% or more.
- Optionally remove the full-size preview, which Photoshop rebuilds from the layers.

## Using it

- **Add files any way you like:** choose them, drop in a whole folder, drag and drop, or paste with Ctrl+V.
- **Compare with a draggable divider or side by side,** zoom smoothly to 100% and beyond, and pan. Huge images stay fast because full resolution loads only when you zoom in.
- **The byte meter** shows each file's new size next to the original. If a result comes out larger, it says so and suggests a fix.
- **Save the way you work:** one file, everything into a folder, a ZIP, or next to the originals with a suffix. Name files with a template such as `{name}-{w}w`, and save extra widths (say 640, 1280 and 1920) in one go.
- **Watch a folder:** new supported files dropped into it are compressed into a `Squeezed` subfolder automatically.
- **Right-click any image** in File Explorer and choose *Compress with Squeeze Studio* (turn it on in Settings; on Windows 11 it's under *Show more options*), or run it from a script (see [Command line](#command-line)).
- **Settings on one page** (Ctrl+,): system, light, dark or true-black AMOLED theme, seven accent colours, reduced motion, automatic compression on or off, the Explorer menu, and the language.
- **15 languages:** English, Arabic, Spanish, French, German, Portuguese, Italian, Russian, Turkish, Chinese, Japanese, Korean, Hindi, Indonesian and Persian, with a full right-to-left layout for Arabic and Persian.

| Light theme | Arabic |
|---|---|
| ![Light theme](docs/screenshots/compare-light.png) | ![Arabic, right to left](docs/screenshots/arabic.png) |

![Settings, with every section on one page](docs/screenshots/settings.png)

**Opens:** The video formats above, JPEG, PNG, WebP, AVIF, HEIC (with Microsoft's free HEIF extension), JPEG XL, TIFF, GIF, SVG, BMP, ICO, TGA, QOI, PDF, PSD and PSB, plus:

- **HDR screenshots (JPEG XR, `.jxr`)** from Xbox Game Bar or NVIDIA, and **Radiance HDR (`.hdr`)**. The bright HDR range is tone-mapped so the result looks right as a normal JPEG, WebP or PNG instead of washed out.
- **Camera RAW**: Canon (CR2, CR3), Nikon (NEF, NRW), Sony (ARW), Fujifilm (RAF), Olympus (ORF), Panasonic (RW2), Pentax (PEF), Samsung (SRW), Adobe DNG and more, through Microsoft's free Raw Image Extension (built into most Windows 11 PCs).

There's no file size limit; a single image can be up to 100 megapixels.

**Saves as:** WebP (also animated), MozJPEG, AVIF, JPEG XL, OxiPNG, fast JPEG, fast PNG, BMP and optimized SVG. PDFs stay PDFs and Photoshop files stay Photoshop files. Video exports use MP4.

## What's new

- **4.0.0-beta.3** makes 1–2 GB Photoshop files finish in seconds instead of minutes, accepts PSDs over 100 megapixels, restores the stable look, and makes the window buttons and Settings respond instantly. Closing during work now asks inside the app.
- **4.0.0-beta.2** adds video compression, trimming, rotation, HEVC on supported hardware and per-file cancellation.
- **3.4.0:** Opens HDR screenshots (JPEG XR), camera RAW photos, ICO icons, TGA, QOI and Radiance HDR.
- **3.3.0:** **Check for updates** in Settings › About. It asks GitHub for the latest version only when you click it, and opens the download page in your browser.
- **3.2.2:** A cleaner Settings page: notes line up with their settings, every language in the list sits evenly, and opening it no longer outlines the first item. Tidier help text and fresh screenshots.
- **3.2.1:** Settings is now a single page. Appearance, Language, General and About scroll together, and the side menu jumps to each section and follows as you scroll.
- **3.2.0:** Photoshop (PSD and PSB) shrinking, JPEG XL output, the interface in 15 languages, a Settings screen with themes and accent colours, the similarity score and "Looks the same" preset, camera data options, HEIC and SVG, filename templates and extra widths, a watch folder, the Explorer menu and a command line.
- **3.1.0:** PDF compression that keeps text intact, and no more file size limits.
- **3.0.0:** the first release: one small EXE built in Rust that opens instantly and compresses with MozJPEG, WebP, AVIF and OxiPNG.

Full notes for each version are on the [releases page](../../releases).

## Install

1. Download [`SqueezeStudio.exe`](../../releases/latest/download/SqueezeStudio.exe) from the [latest release](../../releases/latest).
2. Run it. There's nothing to install, and it opens straight away.

It needs Windows 10 or 11 (64-bit) with Microsoft Edge WebView2, which is built into Windows 11 and most up-to-date Windows 10 PCs. Settings are saved in a small file next to the EXE, so you can keep it on a USB stick.

### "Windows protected your PC"

Code signing through SignPath Foundation is being set up (see the policy below). Until a signed release is out, Windows SmartScreen may warn you the first time. Click **More info**, then **Run anyway**. SmartScreen warns about any unsigned app from a new publisher; it doesn't mean a problem was found.

To check that your download is exactly the file published here, compare its SHA-256 hash with `SHA256SUMS.txt` in the release:

```powershell
Get-FileHash .\SqueezeStudio.exe -Algorithm SHA256
```

## Command line

The same EXE works from a terminal or a script. It writes next to each original unless you give `--out`:

```powershell
SqueezeStudio.exe compress photo.jpg                        # Balanced preset
SqueezeStudio.exe compress .\shots --preset looks-same --out .\small
SqueezeStudio.exe compress .\photos --format avif --quality 60 --width 1600
SqueezeStudio.exe compress design.psd                       # a smaller PSD, every layer kept
SqueezeStudio.exe compress --help                           # every option
```

Presets: `balanced`, `quality`, `small`, `lossless`, `web`, `looks-same`, and `last` for the settings you last used in the app. It exits with 0 when every file worked, 1 if any failed and 2 for a usage error.

## Privacy and security

- **Offline.** The app has no telemetry and your files never leave your computer. It goes online only when you click **Check for updates** in Settings › About, and then only to read the latest version number from GitHub; downloading stays in your browser.
- **Locked-down window.** The interface runs under a strict Content Security Policy and can only reach a small set of local commands; images are served from a private local address.
- **Your files stay untouched.** Compression works on a private copy of each file, and saving only ever creates new files.
- **Open source.** All of the code is here to read and build yourself.

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

Release builds are made by GitHub Actions from this repository's source ([workflow](.github/workflows/release.yml)), and each signing request is approved by hand.

| Role | Members |
|---|---|
| Committers and reviewers | [eslamoustafa](https://github.com/eslamoustafa) |
| Approvers | [eslamoustafa](https://github.com/eslamoustafa) |

## Build from source

You need [Rust](https://rustup.rs) (MSVC toolchain), [NASM](https://www.nasm.us) and [Ninja](https://ninja-build.org) (`pip install ninja`) on your `PATH` (Ninja builds the JPEG XL encoder with MSVC), and [Node.js](https://nodejs.org).

```powershell
npm install
npm test           # engine tests
npm start          # run the app
npm run build      # src-tauri\target\release\squeeze-studio.exe
npm run smoke      # drives the built app end to end (17 checks)
$env:SQUEEZE_PDF='C:\path\to\file.pdf'; node scripts/pdf-smoke.cjs   # the PDF flow and the Settings page (8 checks)
node scripts/screenshots.cjs   # refreshes the README screenshots from the built app
```

<details>
<summary>How it's put together</summary>

- `src-tauri/src/engine.rs` decodes, resizes, colour-manages and encodes images, with its tests.
- `src-tauri/src/pdf.rs` shrinks PDFs: it recompresses embedded photos, merges duplicate objects and rewrites the file compactly, leaving text and vector content as they are.
- `src-tauri/src/psd.rs` shrinks Photoshop files: it reads the layer structure, rewrites only the pixel compression and the document history, then reads the result back and compares it with the original.
- `src-tauri/src/cli.rs` is the command line, the watch folder and the Explorer menu; `meta.rs` handles camera data and `wic.rs` opens HEIC, camera RAW and JPEG XR through Windows.
- `src-tauri/src/main.rs` is the app: the image queue, two compression workers, previews for huge images, saving and preferences.
- `src-tauri/src/bridge.js` connects the interface to Rust and draws the window controls.
- `ui/` is the interface: plain HTML, CSS and JavaScript, with the text in 15 languages (`i18n.js`).
- `scripts/smoke.cjs` drives the real app through imports, compression, comparison, presets, paste, drag and drop and every save path.

</details>


## License

Squeeze Studio is free software under the [GNU GPL v3 or later](LICENSE). The projects it builds on and their licenses are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
