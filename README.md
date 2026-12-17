<p align="center"><img src="ui/icon.png" width="80" alt=""></p>

<h1 align="center">Squeeze Studio</h1>

<p align="center">
  <strong>Compress images, PDFs and Photoshop files on Windows. Try video in the beta.</strong><br>
  Free and open source · Works offline · No installer · 15 languages
</p>

<p align="center">
  <a href="https://github.com/eslamoustafa/squeeze-studio/releases/latest/download/SqueezeStudio.exe"><img src="docs/buttons/stable.svg" alt="Download stable 3.4.0 for Windows x64" width="176" height="28"></a>
  <a href="https://github.com/eslamoustafa/squeeze-studio/releases/download/v4.0.0-beta.3/SqueezeStudio.exe"><img src="docs/buttons/beta.svg" alt="Download 4.0.0-beta.3 for Windows x64 with video compression" width="205" height="28"></a>
  <a href="https://github.com/eslamoustafa/squeeze-studio/releases"><img src="docs/buttons/releases.svg" alt="All releases, notes and SHA-256 checksums" width="196" height="28"></a>
</p>

<p align="center">
  <a href="#supported-formats">Supported formats</a> ·
  <a href="#unsupported-formats">Unsupported formats</a> ·
  <a href="#video-beta">Video beta</a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="#command-line">Command line</a>
</p>

| Which version should I download? | Best for | Windows 10 / 11 · 64-bit |
|---|---|---|
| **[Stable 3.4.0](https://github.com/eslamoustafa/squeeze-studio/releases/latest)** | Everyday use with images, PDFs, PSDs and PSBs | [Download EXE · 32.5 MB](https://github.com/eslamoustafa/squeeze-studio/releases/latest/download/SqueezeStudio.exe) |
| **[Beta 4.0.0-beta.3](https://github.com/eslamoustafa/squeeze-studio/releases/tag/v4.0.0-beta.3)** | Everything in stable, plus video and per-file cancellation | [Download EXE · 31.2 MB](https://github.com/eslamoustafa/squeeze-studio/releases/download/v4.0.0-beta.3/SqueezeStudio.exe) |

Both downloads are named `SqueezeStudio.exe`. **Put them in separate folders** to keep their settings separate. The in-app update check follows stable releases.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/compare-dark.png">
  <img src="docs/screenshots/compare-light.png" alt="Squeeze Studio compares a landscape before and after compression with a movable divider and shows the sizes of four files in the queue.">
</picture>

Drop in a folder, compare the originals with the compressed copies, then save the results you want. Squeeze Studio shows the size change for each file and never overwrites your originals.

## Supported formats

**Yes** means the app accepts the format as input. **Windows** means a compatible Windows decoder is required. The last column shows what you can save.

### Images and animation

| Input | Stable | Beta | Output and limitations |
|---|---|---|---|
| JPEG / JPG, PNG, WebP, AVIF, JPEG XL (JXL), BMP | Yes | Yes | Choose any of these six still-image formats. BMP is uncompressed. |
| TIFF / TIF, ICO, TGA, QOI | Yes | Yes | Export a still image in one of the six formats above. No TIFF or icon export. |
| HEIC, HEIF | Windows | Windows | Convert to a still image. May need HEIF Image Extensions and a compatible codec. |
| Camera RAW, including DNG, CR2, CR3, NEF, ARW, RAF, ORF and RW2 | Windows | Windows | Export a rendered image. Camera support depends on the Windows Raw Image Extension. |
| JPEG XR (JXR, WDP, HDP) | Windows | Windows | Convert HDR screenshots to a standard-range image. |
| Radiance HDR (.hdr) | Yes | Yes | Tone-map to a standard-range image such as JPEG or PNG. |
| GIF, animated WebP | Yes | Yes | Save animation as WebP, or choose **First frame only** for a still. No GIF export. |
| SVG | Yes | Yes | Choose SVG to keep vectors, or export a raster image. |

<details>
<summary>All camera RAW extensions accepted by the file picker</summary>

`3fr`, `arw`, `cr2`, `cr3`, `dcr`, `dng`, `erf`, `iiq`, `kdc`, `mos`, `mrw`, `nef`, `nrw`, `orf`, `pef`, `raf`, `rw2`, `rwl`, `sr2`, `srf`, `srw`, `x3f`.

</details>

### Documents and design files

| Input | Stable | Beta | Output and limitations |
|---|---|---|---|
| PDF | Yes | Yes | PDF. Recompress embedded photos while preserving text, fonts and vector drawings. Locked PDFs are skipped. |
| Photoshop PSD, PSB | Yes | Yes | Same format with editable layers. Layer pixels are verified before the smaller copy is accepted. Some colour modes and bit depths have limited previews. |

### Video

| Input container | Stable | Beta | Output and limitations |
|---|---|---|---|
| MP4, M4V, MOV | No | Windows | MP4 with H.264 or hardware HEVC, plus AAC or no sound. |
| MKV, WebM | No | Windows | MP4. Some MKVs report the wrong frame rate and are rejected. |
| AVI, WMV, ASF | No | Windows | MP4 if Windows Media Foundation can decode the streams. |
| MTS, M2TS, TS, 3GP, 3G2 | No | Windows | MP4. Compatibility depends on the recording and installed codecs. |

The extension identifies the container. For example, two MP4s can use different video codecs. HEVC, VP9 and AV1 inputs may need Microsoft Store extensions. The original preview may show a still frame even when conversion works.

## Unsupported formats

These are examples where reducing embedded media or converting uncompressed data could save space. Neither release supports these workflows today. This list is not a release schedule.

| Format or workflow | Why a smaller copy could help |
|---|---|
| Animated PNG (APNG) with animation preserved | Screen recordings and animated graphics can contain many similar frames. |
| OpenEXR (.exr) and DPX image sequences | High-bit-depth renders can be large. A lightweight preview could be useful for review. |
| FLV and VOB video input | Older recordings and high-bitrate MPEG-2 footage could benefit from conversion to MP4. |
| PowerPoint (.pptx) and Word (.docx) | Full-resolution photos can account for most of a presentation or report. |
| Illustrator (.ai) and InDesign (.indd) | Documents with embedded high-resolution images can be much larger than their screen previews. |
| Uncompressed WAV and AIFF audio | Long PCM recordings could be smaller with lossless audio compression. |

## Video beta

[Download the video beta](https://github.com/eslamoustafa/squeeze-studio/releases/download/v4.0.0-beta.3/SqueezeStudio.exe) · [Release notes](https://github.com/eslamoustafa/squeeze-studio/releases/tag/v4.0.0-beta.3) · [Video source](https://github.com/eslamoustafa/squeeze-studio/tree/video-4.0)

- **Start with Balanced.** It caps the shorter side at 1080 pixels by default. Choose **High quality** or adjust resolution to retain 4K.
- **Choose a codec.** H.264 is the default. HEVC appears on PCs with a compatible hardware encoder. It can save space, but some browsers cannot play it.
- **Set a size target.** Try 8, 25 or 50 MB, or enter a custom value. Check the final size before sending. Targets are estimates.
- **Trim and compare.** Enter start and end times in seconds, rotate 90°, cap frame rate or remove sound. Play the original and result together.
- **Manage a batch.** Watch each file’s progress and cancel one item without stopping the rest. GPU acceleration is on by default.

**Known limits.** HDR video becomes SDR. If Windows misreads the frame rate of an MKV from OBS or FFmpeg, remux it to MP4 first. Trimming, muting, rotating or requesting HEVC can produce a larger copy.

## Getting started

1. Download the version you want above. Windows 10 or 11 x64 with Microsoft Edge WebView2 is required.
2. Run `SqueezeStudio.exe`. Settings are saved beside the executable when the folder is writable.
3. Drop files or a folder into the window. Compression starts automatically unless you disable it in Settings.
4. Compare the result, then save one copy, a folder, a ZIP, or copies beside the originals.

**Limits.** Up to 2,000 files per queue and 100 megapixels per image. Animated WebP export allows up to 400 megapixels across all frames. ZIP export accepts up to 128 MiB of results. For larger batches, save to a folder.

<details>
<summary>Verify a download</summary>

The current downloads are unsigned, so Windows SmartScreen may display a warning. Get `SHA256SUMS.txt` from the matching [stable](https://github.com/eslamoustafa/squeeze-studio/releases/tag/v3.4.0) or [beta](https://github.com/eslamoustafa/squeeze-studio/releases/tag/v4.0.0-beta.3) release. Compare its value with the output of this command in the download folder.

```powershell
Get-FileHash .\SqueezeStudio.exe -Algorithm SHA256
```

If the values differ, do not run the file.

</details>

## Compression tools

### Photos and graphics

Compare with a movable divider or side by side. Zoom to 100% to check fine detail. The similarity score is a guide, so inspect sharp edges and small text before saving.

- **JPEG** uses MozJPEG or a faster encoder. **PNG** offers OxiPNG optimization or fast encoding. **JPEG XL** can repack JPEG data losslessly. Keep metadata if you need the complete original JPEG stream.
- Resize, rotate, flip, reduce colours, remove a transparent border or export several widths. Choose whether to strip camera metadata, keep it or remove GPS coordinates.
- The image engines include WebP, AVIF, MozJPEG and OxiPNG, also used by [Squoosh](https://squoosh.app).

<details>
<summary>Image presets and export sizes</summary>

| Preset | Starting point |
|---|---|
| Balanced | WebP, quality 82 |
| High quality | WebP, quality 94, full chroma resolution |
| Smallest file | AVIF, quality 60 |
| Lossless | Lossless WebP |
| Looks the same | Search for a 99.5% similarity score |
| Under 1 MB | Aim for 1,000 KB with WebP |
| Web | WebP, up to 1920 × 1920 |
| Portfolio | WebP, up to 2560 × 2560 |
| Behance | JPEG, up to 1400 px wide |
| Dribbble | JPEG, up to 1600 × 1200 |
| Instagram | JPEG, up to 1080 × 1350 |

Presets keep the aspect ratio and avoid enlarging images. Save your own preset for repeated work.

</details>

### PDFs and Photoshop

**PDFs.** Choose a photo resolution from 100 ppi for screens to 300 ppi for print, or keep the original detail. Text stays selectable and searchable where it was before. Photo-heavy PDFs generally benefit more than text-only documents.

<details>
<summary>Example PDF results with Balanced</summary>

| Document | Original | Compressed |
|---|---:|---:|
| CV with photos | 8.5 MB | 0.5 MB |
| Company profile | 32.5 MB | 4.5 MB |
| Brand book | 60.8 MB | 18.8 MB |
| Design book | 78.7 MB | 25.6 MB |

These are individual examples. Savings depend on the embedded images and their existing compression.

</details>

**PSD and PSB.** Remove accumulated document history and use lossless layer compression. Squeeze Studio checks the rewritten file against the original and keeps the original if verification fails. Removing the full-size composite preview is optional and can hide previews in other apps.

### Batch workflow

- Set a filename template such as `{name}-{w}w`, export extra image widths or watch a folder for new files. Watched results go into a `Squeezed` subfolder.
- Enable **Compress with Squeeze Studio** in Settings for File Explorer. On Windows 11, look under **Show more options**.
- Choose system, light, dark or AMOLED mode, seven accent colours and reduced motion. [View settings](docs/screenshots/settings.png) · [View Arabic layout](docs/screenshots/arabic.png)
- Available in English, Arabic, Spanish, French, German, Portuguese, Italian, Russian, Turkish, Chinese, Japanese, Korean, Hindi, Indonesian and Persian. Arabic and Persian use right-to-left layouts.

## What's new

- **[4.0.0-beta.3](https://github.com/eslamoustafa/squeeze-studio/releases/tag/v4.0.0-beta.3)** makes 1–2 GB Photoshop files finish in seconds, accepts PSDs over 100 megapixels, restores the stable look and makes the window buttons and Settings respond instantly.
- **[4.0.0-beta.2](https://github.com/eslamoustafa/squeeze-studio/releases/tag/v4.0.0-beta.2)** adds video compression, hardware acceleration, trimming, HEVC where available, and per-file cancellation.
- **[3.4.0 stable](https://github.com/eslamoustafa/squeeze-studio/releases/tag/v3.4.0)** adds JPEG XR and Radiance HDR, camera RAW, ICO, TGA and QOI.
- **[Earlier releases](https://github.com/eslamoustafa/squeeze-studio/releases)** cover PDF and Photoshop support, JPEG XL, custom presets, watch folders, languages and manual update checks.

## Command line

Run these examples in PowerShell from the folder containing the EXE. Use `--out` to choose a destination. By default, the app saves a new file beside the original.

```powershell
.\SqueezeStudio.exe compress --preset balanced .\photo.jpg | Out-Host
.\SqueezeStudio.exe compress --preset looks-same --out .\small .\shots | Out-Host
.\SqueezeStudio.exe compress --format avif --quality 60 --width 1600 .\photos | Out-Host
.\SqueezeStudio.exe compress .\design.psd | Out-Host
.\SqueezeStudio.exe compress --help | Out-Host
```

With the **video beta** you can also run

```powershell
.\SqueezeStudio.exe compress --preset balanced --height 720 --audio none .\clip.mp4 | Out-Host
```

Image presets include `balanced`, `quality`, `small`, `lossless`, `web`, `looks-same` and `last`. Without a preset the app uses your last settings when available. Exit codes are 0 for success, 1 for a file failure and 2 for invalid usage.

## Privacy and security

Files are processed on your computer. No uploads, telemetry or account are required. **Settings → About → Check for updates** contacts GitHub only when you click it. The app reads the latest stable version and opens the download page in your browser on request.

The interface uses a strict Content Security Policy and serves previews from a private local address. Saving creates new files.

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

## Code signing policy

The current downloads are unsigned. The [release workflow](.github/workflows/release.yml) includes optional signing through [SignPath.io](https://about.signpath.io) and [SignPath Foundation](https://signpath.org). Signing requires configuration and manual approval.

| Role | Members |
|---|---|
| Committers and reviewers | [eslamoustafa](https://github.com/eslamoustafa) |
| Approvers | [eslamoustafa](https://github.com/eslamoustafa) |

## Build from source

Use `main` for stable or [`video-4.0`](https://github.com/eslamoustafa/squeeze-studio/tree/video-4.0) for the video beta. On Windows, install [Rust](https://rustup.rs) with the MSVC toolchain, Visual Studio C++ Build Tools, [Node.js](https://nodejs.org), [NASM](https://www.nasm.us), [CMake](https://cmake.org) and [Ninja](https://ninja-build.org). Make sure the tools are on your `PATH`.

```powershell
$env:CMAKE_GENERATOR = "Ninja"
npm ci
npm test
npm start          # Close the development app before building
npm run build      # src-tauri\target\release\squeeze-studio.exe
npm run smoke      # End-to-end checks against the built EXE
```

<details>
<summary>Source layout and additional checks</summary>

| Path | Purpose |
|---|---|
| [engine.rs](src-tauri/src/engine.rs) | Image decoding, resizing, colour management, encoding and similarity |
| [pdf.rs](src-tauri/src/pdf.rs) · [psd.rs](src-tauri/src/psd.rs) | PDF photo compression and Photoshop layer verification |
| [video.rs on the beta branch](https://github.com/eslamoustafa/squeeze-studio/blob/video-4.0/src-tauri/src/video.rs) | Windows Media Foundation video processing |
| [cli.rs](src-tauri/src/cli.rs) · [meta.rs](src-tauri/src/meta.rs) · [wic.rs](src-tauri/src/wic.rs) | Command line, watch folders, Explorer, metadata and Windows image codecs |
| [main.rs](src-tauri/src/main.rs) · [bridge.js](src-tauri/src/bridge.js) · [ui](ui/) | Queue, previews, exports and the HTML, CSS and JavaScript interface |
| [scripts](scripts/) | End-to-end tests and README screenshots |

```powershell
$env:SQUEEZE_PDF = "C:\path\to\file.pdf"
node scripts/pdf-smoke.cjs
node scripts/screenshots.cjs
```

</details>

## License

Squeeze Studio is free software under the [GNU GPL v3 or later](LICENSE). See [third-party notices](THIRD-PARTY-NOTICES.md) for the libraries and their licences.
