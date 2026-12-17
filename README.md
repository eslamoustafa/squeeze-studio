<p align="center"><img src="ui/icon.png" width="96" alt="Squeeze Studio icon"></p>

<h1 align="center">Squeeze Studio</h1>

<p align="center">Make images and PDFs smaller without making them worse. A fast, offline compressor for Windows, in English and Arabic.</p>

<p align="center"><a href="../../releases/latest/download/SqueezeStudio.exe"><b>Download SqueezeStudio.exe</b></a> · 25 MB · Windows 10 and 11</p>

![Squeeze Studio comparing an original photo with its compressed version](docs/screenshots/compare-dark.png)

Drop in a batch of images, pick a preset, and Squeeze Studio compresses each one as it arrives. Drag the divider to compare the original with the result at any zoom, then save one image, a folder or a ZIP. Everything runs on your computer: no uploads, no account, no internet needed.

It uses the codecs behind Google's [Squoosh](https://squoosh.app) (MozJPEG, WebP, AVIF, OxiPNG), compiled natively in Rust, so it is small and quick: one 25 MB file that opens in about half a second.

## Features

- **Batch compression.** Add files, a whole folder, drag and drop, or paste with Ctrl+V. Each image is compressed as soon as it's added, and changing a setting updates the result.
- **See the difference before you save.** Compare with a draggable divider or side by side, zoom smoothly to 100% and beyond, and pan. Huge images (up to 100 megapixels) stay fast because the view loads full resolution only when you zoom in.
- **PDFs too.** Shrink a heavy PDF by recompressing only the photos inside it. Text, fonts and drawings are never touched, so text stays sharp, selectable and searchable. Choose a preset (Balanced, High quality, Smallest file or Keep images), the image quality and resolution, and compare the original and compressed PDF side by side before saving. Password-protected PDFs are left alone.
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
- **English and Arabic,** with a full right-to-left layout, and light and dark themes.

| Light theme | Arabic |
|---|---|
| ![Light theme](docs/screenshots/compare-light.png) | ![Arabic, right to left](docs/screenshots/arabic.png) |

**Saves as:** WebP, MozJPEG, AVIF, OxiPNG, fast JPEG, fast PNG and BMP.
**Opens:** JPEG, PNG, WebP, AVIF, JPEG XL, TIFF, GIF, SVG, BMP and PDF. There's no file size limit; a single image can be up to 100 megapixels.

## Install

1. Download [`SqueezeStudio.exe`](../../releases/latest/download/SqueezeStudio.exe) from the [latest release](../../releases/latest).
2. Run it. There's nothing to install, and it opens straight away.

It needs Windows 10 or 11 (64-bit) with Microsoft Edge WebView2, which is built into Windows 11 and most up-to-date Windows 10 PCs. Settings are saved in a small file next to the EXE, so you can keep it on a USB stick.

### "Windows protected your PC"

The EXE isn't code-signed yet, so Windows SmartScreen may warn you the first time. Click **More info**, then **Run anyway**. SmartScreen warns about any unsigned app from a new publisher; it doesn't mean a problem was found.

To check that your download is exactly the file published here, compare its SHA-256 hash with `SHA256SUMS.txt` in the release:

```powershell
Get-FileHash .\SqueezeStudio.exe -Algorithm SHA256
```

## Privacy and security

- **Fully offline.** The app makes no network requests and has no telemetry. Images never leave your computer.
- **Locked-down window.** The interface runs under a strict Content Security Policy and can only reach a small set of local commands; images are served from a private local address.
- **Your files stay untouched.** Compression works on a private copy of each file, and saving only ever creates new files.
- **Open source.** All of the code is here to read and build yourself.

## Build from source

You need [Rust](https://rustup.rs) (MSVC toolchain), [NASM](https://www.nasm.us) on your `PATH`, and [Node.js](https://nodejs.org).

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
- `src-tauri/src/main.rs` is the app: the image queue, two compression workers, previews for huge images, saving and preferences.
- `src-tauri/src/bridge.js` connects the interface to Rust and draws the window controls.
- `ui/` is the interface: plain HTML, CSS and JavaScript, with the English and Arabic text.
- `scripts/smoke.cjs` drives the real app through imports, compression, comparison, presets, paste, drag and drop and every save path.

</details>


## License

Squeeze Studio is free software under the [GNU GPL v3 or later](LICENSE). The projects it builds on and their licenses are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
