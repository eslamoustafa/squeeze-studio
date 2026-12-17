<p align="center"><img src="ui/icon.png" width="96" alt="Squeeze Studio icon"></p>

<h1 align="center">Squeeze Studio</h1>

<p align="center">Make images, PDFs and Photoshop files smaller without making them worse. A fast, offline compressor for Windows, in 15 languages.</p>

<p align="center"><a href="../../releases/latest/download/SqueezeStudio.exe"><b>Download SqueezeStudio.exe</b></a> · 25 MB · Windows 10 and 11</p>

![Squeeze Studio comparing an original photo with its compressed version](docs/screenshots/compare-dark.png)

Drop in a batch of images, pick a preset, and Squeeze Studio compresses each one as it arrives. Drag the divider to compare the original with the result at any zoom, then save one image, a folder or a ZIP. Everything runs on your computer: no uploads, no account, no internet needed.

It uses the codecs behind Google's [Squoosh](https://squoosh.app) (MozJPEG, WebP, AVIF, OxiPNG), compiled natively in Rust, so it is small and quick: one 25 MB file that opens in about half a second.

## Features

- **Batch compression.** Add files, a whole folder, drag and drop, or paste with Ctrl+V. Each image is compressed as soon as it's added, and changing a setting updates the result.
- **See the difference before you save.** Compare with a draggable divider or side by side, zoom smoothly to 100% and beyond, and pan. Huge images (up to 100 megapixels) stay fast because the view loads full resolution only when you zoom in.
- **PDFs too.** Shrink a heavy PDF by recompressing only the photos inside it. Text, fonts and drawings are never touched, so text stays sharp, selectable and searchable. Choose a preset (Balanced, High quality, Smallest file or Keep images), the image quality and resolution, and compare the original and compressed PDF side by side before saving. Password-protected PDFs are left alone.
- **Photoshop files (PSD and PSB).** Squeeze Studio makes them smaller without touching a single layer: it clears the old "document history" list that copy-pasting between files makes grow, and stores the layers with Photoshop's own lossless ZIP compression. Layers, text, masks and effects stay exactly as they are, and the file opens in Photoshop as before. Every pixel is checked after shrinking, and if anything differs the original is kept. Works with 8, 16 and 32-bit documents. Typical layered files come out 20 to 50% smaller, and 16-bit files saved without compression often shrink by 80% or more. You can also remove the full-size preview, which Photoshop rebuilds from the layers.
- **JPEG XL output,** the smallest files of all. A JPEG can also be repacked into JPEG XL losslessly: about 20% smaller, and the exact original JPEG can be rebuilt from it bit for bit. Fewer apps open JPEG XL, so it's not the default.
- **A similarity score,** so you know whether you'd see the difference. The "Looks the same" option picks the lowest quality that still scores 99.5%, image by image.
- **Camera data, your choice.** Remove it all (the default), keep it, or keep everything except the GPS location. Photos are always turned the right way up.
- **More ways in and out.** Opens HEIC photos from iPhones (with Microsoft's free HEIF extension), keeps GIF and WebP animations as animated WebP, and optimizes SVG files while keeping them vector.
- **Your filenames, several sizes.** Name files with a template such as `{name}-{w}w`, and save extra widths (say 640, 1280 and 1920) in one go. Trim transparent edges or fill transparency with a colour.
- **Watch a folder.** New images dropped into it are compressed into a `Squeezed` subfolder automatically.
- **Right-click and command line.** Turn on "Compress with Squeeze Studio" in the Explorer menu (on Windows 11 it's under *Show more options*), or run it from a script (see below).
- **The byte meter.** Each image shows its new size against the original. If a result comes out larger, it says so and suggests a fix.
- **Presets for where the image is going:**

  | Preset | Output |
  |---|---|
  | Balanced | WebP, quality 82 |
  | High quality | WebP, quality 94, full colour detail |
  | Smallest file | AVIF, quality 60 |
  | Lossless | WebP lossless, pixel-identical |
  | Web | WebP, up to 1920 px |
  | Portfolio | WebP, quality 90, up to 2560 px |
  | Behance | JPEG, quality 90, 1400 px wide |
  | Dribbble | JPEG, quality 90, up to 1600 × 1200 |
  | Instagram | JPEG, quality 90, up to 1080 × 1350 |
  | Under 1 MB | WebP at the highest quality that fits in 1 MB |

  Presets only shrink images, never enlarge them. Save your own settings as presets too.
- **More control when you want it.** Resize, rotate and flip, a target file size, colour palette reduction, grayscale, chroma subsampling, and each codec's advanced options.
- **Safe saving.** Originals are never overwritten. Save next to the originals with a filename suffix, to a folder, or as a ZIP.
- **Settings that matter.** System, light, dark or true-black AMOLED theme, seven accent colours, reduced motion, automatic compression on or off, and the Explorer menu, all in one place (Ctrl+,).
- **15 languages:** English, Arabic, Spanish, French, German, Portuguese, Italian, Russian, Turkish, Chinese, Japanese, Korean, Hindi, Indonesian and Persian, with a full right-to-left layout for Arabic and Persian.

| Light theme | Arabic |
|---|---|
| ![Light theme](docs/screenshots/compare-light.png) | ![Arabic, right to left](docs/screenshots/arabic.png) |

**Saves as:** WebP (also animated), MozJPEG, AVIF, OxiPNG, fast JPEG, fast PNG, BMP and optimized SVG. PDFs stay PDFs and Photoshop files stay Photoshop files.
**Opens:** JPEG, PNG, WebP, AVIF, HEIC, JPEG XL, TIFF, GIF, SVG, BMP, PDF, PSD and PSB. There's no file size limit; a single image can be up to 100 megapixels.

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

- **Fully offline.** The app makes no network requests and has no telemetry. Images never leave your computer.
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
$env:SQUEEZE_PDF='C:\path\to\file.pdf'; node scripts/pdf-smoke.cjs   # the PDF flow (7 checks)
```

<details>
<summary>How it's put together</summary>

- `src-tauri/src/engine.rs` decodes, resizes, colour-manages and encodes images, with its tests.
- `src-tauri/src/pdf.rs` shrinks PDFs: it recompresses embedded photos, merges duplicate objects and rewrites the file compactly, leaving text and vector content as they are.
- `src-tauri/src/psd.rs` shrinks Photoshop files: it reads the layer structure, rewrites only the pixel compression and the document history, then reads the result back and compares it with the original.
- `src-tauri/src/cli.rs` is the command line, the watch folder and the Explorer menu; `meta.rs` handles camera data and `wic.rs` opens HEIC through Windows.
- `src-tauri/src/main.rs` is the app: the image queue, two compression workers, previews for huge images, saving and preferences.
- `src-tauri/src/bridge.js` connects the interface to Rust and draws the window controls.
- `ui/` is the interface: plain HTML, CSS and JavaScript, with the text in 15 languages (`i18n.js`).
- `scripts/smoke.cjs` drives the real app through imports, compression, comparison, presets, paste, drag and drop and every save path.

</details>


## License

Squeeze Studio is free software under the [GNU GPL v3 or later](LICENSE). The projects it builds on and their licenses are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
