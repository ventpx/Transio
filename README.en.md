<p align="center">
  <img src="desktop/assets/Transio-128.png" width="96" height="96" alt="Transio">
</p>

# Transio

[简体中文](README.md) · **English**

Transio is a desktop translator, dictionary, and screen capture tool for Windows, macOS, and Linux, written in Rust. Select text to compare translations from several providers alongside local dictionary entries. If you can't select the text, capture part of the screen, review the OCR results, and translate just the passages you need.

[Download the latest release](https://github.com/ventpx/Transio/releases/latest) · [User guide (中文)](docs/usage.md) · [Performance and memory](#performance-and-memory) · [HTTP API (中文)](server/README.md) · [Report an issue](https://github.com/ventpx/Transio/issues/new/choose)

## Download and install

Each [v0.3.0 release package](https://github.com/ventpx/Transio/releases/tag/v0.3.0) includes the desktop app and a standalone HTTP server. Before upgrading, quit Transio from the system tray or menu bar.

| Platform | Download | Installation |
| --- | --- | --- |
| Windows x64 | [EXE · 10.8 MiB](https://github.com/ventpx/Transio/releases/download/v0.3.0/Transio-v0.3.0-windows-x86_64.exe) | Run the installer and open Transio from the Start menu. |
| macOS 13+ · Apple Silicon | [DMG · 19.5 MiB](https://github.com/ventpx/Transio/releases/download/v0.3.0/Transio-v0.3.0-macos-arm64.dmg) | Drag Transio to Applications, launch it, and open it from the menu bar. |
| Ubuntu / Debian amd64 · glibc 2.39+ | [DEB · 17.6 MiB](https://github.com/ventpx/Transio/releases/download/v0.3.0/Transio-v0.3.0-linux-x86_64.deb) | Double-click the package or run `sudo apt install ./Transio-v0.3.0-linux-x86_64.deb` in your downloads directory. |

The Windows installer is unsigned. The macOS app uses an ad hoc signature and has not been notarized by Apple. See the [verification instructions](docs/releases.md) and [SHA256SUMS](https://github.com/ventpx/Transio/releases/download/v0.3.0/SHA256SUMS).

## Getting started

Enable a provider in **Settings → Services** or drag a local MDX dictionary into the query window. Type text and press **Enter** to translate. Use **Shift + Enter** for a new line. Some online providers require an API key.

| Action | Windows / Linux default | macOS default |
| --- | --- | --- |
| Open the input window | Alt + A | ⌥A |
| Translate selected text | Alt + D | ⌥D |
| Translate a screenshot | Alt + S | ⌥S |
| Capture text and copy it | Alt + Shift + S | ⌥⇧S |
| Capture and annotate (opt-in) | Ctrl + Shift + 4 | Double-tap ⌘ |

On macOS, grant Accessibility permission to read selections and Screen Recording permission to take screenshots. On Wayland, the desktop portal manages global shortcuts. See [system integration (中文)](docs/usage.md#系统集成).

## Translation, dictionaries, and review

- **Compare translations.** Choose providers and their order separately for the main, mini, and fixed windows. Use the mini window for quick dictionary lookups and the main window to compare translations from Youdao and Google.
- **Look up words offline.** Load MDX dictionaries with linked entries and illustrations from companion MDD files. On macOS you can also search system dictionaries.
- **Read text in images.** Capture the screen, open an image, or paste one from the clipboard. [OCR Preview (中文)](docs/usage.md#ocr-预览) runs locally. Compare detected regions with the original image, copy text, or send a selection for translation.
- **Work with language models.** Connect to a local Ollama instance or an OpenAI-compatible endpoint for streaming translation, sentence analysis, and rewriting. You can [choose a model for each provider (中文)](docs/models.md).
- **Review vocabulary.** Manage history and favorites, keep a local vocabulary notebook, or add cards to Anki through AnkiConnect.

**Offline use.** Online translation sends the source text to the providers you enable. Cloud OCR sends the image to your chosen provider. For offline use, disable online providers, load a local dictionary, and set language detection and OCR to run locally. Download any Ollama models in advance.

## Capture and annotate

In **Settings → Capture**, turn on **Enable experimental capture** and save. Choose **Capture & Annotate** from the system tray or menu bar. This tool works independently of screenshot translation. Selecting a region does not automatically start OCR or translation.

![Annotation toolbar in Chinese showing line styles, color presets, the color wheel, and an 8 px stroke](docs/images/capture-toolbar.png)

- **Regions and scrolling capture.** Click a window or drag to select a region, then resize it using the corners or edge handles. For long pages, start scrolling capture before annotating and scroll inside the selection. Scrolling capture supports Windows, macOS, and Linux X11.
- **Annotations and colors.** Draw arrows, solid or dashed lines, rectangles, and ellipses. Add text, numbers, highlights, or pixelation. New annotations use an 8 px base stroke. Click the color wheel for a custom color. With the magnifier visible, press C to copy RGB or Shift + C to copy HEX.
- **Style and export.** Adjust corners, padding, shadows, and backgrounds. Copy the result, save a PNG, or pin the image in place. Search and star previous captures. Uploads are off by default. To send an image, configure your own HTTPS endpoint and click Upload.

## Performance and memory

Transio renders the interface on the CPU with iced and tiny-skia. During resizing, the renderer reuses the full-resolution screenshot and combines overlapping redraw regions. Large images use a preview scaled to fit within 1700 × 3000 pixels. Exports use the original image. Undo stores changes to annotations and selection geometry without copying the entire screenshot at each step.

Scrolling capture stitches up to 100 frames and limits the canvas to 256 MiB. The process uses additional memory for the source image, previews, and other data.

**Windows measurements.** These results come from a local release build using the same source as [v0.3.0](https://github.com/ventpx/Transio/tree/v0.3.0), tested on one Windows 11 PC with an AMD Ryzen AI 7 H 350, 32 GB of RAM, and a 2880 × 1800 display at 200% scaling.

| Scenario | Working set | Private bytes |
| --- | ---: | ---: |
| Idle in the tray, windows closed | 31.9 MiB | 20.6 MiB |
| Full-screen selection overlay open | 138.3 MiB | 105.5 MiB |
| Editing a 1370 × 470 pixel selection | 147.8 MiB | 112.9 MiB |
| Starting 3 seconds after canceling capture | 54.9 MiB | 20.2 MiB |

Each value is the median of 20 samples taken 250 ms apart. The working set measures pages resident in physical memory. Private bytes measure committed memory exclusive to the process. The two measures overlap and should not be added. Only the Transio desktop process was measured. External model servers are excluded. Memory use varies with display resolution, monitor count, dictionaries, and image size.

**Drag responsiveness.** We tested selecting, shrinking, and expanding a region with horizontal and diagonal drags. Each drag lasted 2.4 seconds and covered 1050 horizontal pixels. Sampling the blue selection edge showed about 60 position updates per second, with median intervals of 15–16 ms. This measures selection redraws. Translation and OCR times depend on the provider, model, and network.

## Development and integration

Open `transio://query?text=hello` from another app to start a query, or use the [local HTTP API (中文)](server/README.md) for translation, language detection, and OCR. The standalone server listens on `127.0.0.1:8080` by default.

Install stable Rust and the [platform dependencies (中文)](docs/development.md), then run either command from the repository root.

```sh
# Desktop app
cargo run --locked -p transio-desktop

# Standalone HTTP server
cargo run --locked -p transio-server
```

[Contributing](CONTRIBUTING.md) · [Development and packaging (中文)](docs/development.md) · [Release process](docs/releases.md)

## Origins and acknowledgments

- **[Easydict](https://github.com/tisfeng/Easydict)** — Thanks to [tisfeng](https://github.com/tisfeng) and all contributors. Much of Transio's interface, interaction design, and functionality comes from Easydict, along with some service icons, language resources, and code. The reference revision was [`26769069`](https://github.com/tisfeng/Easydict/tree/26769069d631e93e16e55145f4f6dc96a4149404).
- **[rust-anything](https://github.com/erkamyaman/rust-anything)** — Thanks to [erkamyaman](https://github.com/erkamyaman) and contributors for the migration tool used in the initial Rust port.
- **Screen and scrolling capture** — The implementation draws on [capcap](https://github.com/realskyrin/capcap/tree/f246c2c) and ScrollSnap. Both MIT license notices are retained.

## License

Transio is licensed under the [GNU GPL v3.0 (GPL-3.0-only)](LICENSE) and retains the original copyright and license notices. The bundled [iced_tiny_skia patch](vendor/iced_tiny_skia/LICENSE) retains its upstream MIT license. Third-party trademarks and service icons belong to their respective owners.
