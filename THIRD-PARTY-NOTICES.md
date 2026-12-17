# Third-party notices

Squeeze Studio is licensed under the GNU General Public License v3.0 or later (see `LICENSE`). It is built on the open-source projects below. Each keeps its own license; the full text of every Rust crate's license ships in its source package on crates.io, and the font and icon licenses are in `licenses/`.

## Application

| Component | Used for | License |
|---|---|---|
| [Tauri](https://tauri.app) and tauri-plugin-dialog | Window, file dialogs and the bridge to the interface | MIT or Apache-2.0 |
| Microsoft Edge WebView2 | Draws the interface (part of Windows, not bundled) | Microsoft Software License |

## Image codecs and processing

| Component | Used for | License |
|---|---|---|
| [libwebp](https://chromium.googlesource.com/webm/libwebp) via webp / libwebp-sys | WebP encoding | BSD-3-Clause (libwebp), MIT or Apache-2.0 (bindings) |
| [MozJPEG](https://github.com/mozilla/mozjpeg) via mozjpeg / mozjpeg-sys | MozJPEG encoding | IJG, Zlib and BSD-3-Clause |
| [ravif](https://github.com/kornelski/cavif-rs) and [rav1e](https://github.com/xiph/rav1e) | AVIF encoding | BSD-3-Clause and BSD-2-Clause |
| [avif-decode](https://github.com/kornelski/avif-decode) and [rav1d](https://github.com/memorysafety/rav1d) | Opening AVIF images | BSD-3-Clause and BSD-2-Clause |
| [OxiPNG](https://github.com/shssoichiro/oxipng) | Lossless PNG optimization | MIT |
| [libimagequant](https://github.com/ImageOptim/libimagequant) | Colour palette reduction | GPL-3.0-or-later |
| [image](https://github.com/image-rs/image), png, zune-jpeg | Opening JPEG, PNG, GIF, WebP, TIFF and BMP; fast PNG | MIT or Apache-2.0 |
| [jpeg-encoder](https://github.com/vstroebel/jpeg-encoder) | Fast JPEG encoding | (MIT or Apache-2.0) and IJG |
| [jxl-oxide](https://github.com/tirr-c/jxl-oxide) | Opening JPEG XL images | MIT or Apache-2.0 |
| [libjxl](https://github.com/libjxl/libjxl) via [jpegxl-rs](https://github.com/inflation/jpegxl-rs) | JPEG XL encoding and lossless JPEG repacking | BSD-3-Clause (libjxl), GPL-3.0-or-later (bindings) |
| [resvg](https://github.com/linebender/resvg) | Opening SVG images | Apache-2.0 or MIT |
| [fast_image_resize](https://github.com/Cykooz/fast_image_resize) | Resizing | MIT or Apache-2.0 |
| [qcms](https://github.com/FirefoxGraphics/qcms) | Converting colour profiles to sRGB | MIT |
| [lopdf](https://github.com/J-F-Liu/lopdf) | Reading and rewriting PDFs | MIT |
| [flate2](https://github.com/rust-lang/flate2-rs) | Unpacking compressed images inside PDFs, Photoshop layer compression | MIT or Apache-2.0 |
| [windows](https://github.com/microsoft/windows-rs) | Opening HEIC photos and the command line console | MIT or Apache-2.0 |
| [rayon](https://github.com/rayon-rs/rayon) | Compressing a PDF's images in parallel | MIT or Apache-2.0 |
| [zip](https://github.com/zip-rs/zip2) | ZIP export | MIT |
| [clipboard-win](https://github.com/DoumanAsh/clipboard-win) | Pasting files copied in Explorer | BSL-1.0 |

## Interface assets

| Component | Used for | License |
|---|---|---|
| [Inter](https://rsms.me/inter/) | Typeface | SIL Open Font License 1.1 (`licenses/inter-LICENSE`) |
| [Lucide](https://lucide.dev) | Icons | ISC (`licenses/lucide-static-LICENSE`) |

## Acknowledgement

The interface and its options follow [Squoosh](https://squoosh.app) by the Google Chrome team. Squeeze Studio is an independent project and isn't affiliated with Google or the Squoosh team.
