<p align="center">
  <img src="desktop/assets/Transio-128.png" width="96" height="96" alt="Transio">
</p>

# Transio

[简体中文](README.md) · **English**

**Translate selected text, read screenshots, and annotate what you see.**

Transio is a desktop translation and screen capture tool for Windows, macOS, and Linux, written in Rust. Select a sentence in a document to compare translations and local dictionary entries. For subtitles, scans, and error dialogs, draw a box around the text to copy it, read a translation in place, or mark up the image.

[Download the latest release](https://github.com/ventpx/Transio/releases/latest) · [User guide (中文)](docs/usage.md) · [Performance and memory](#performance-and-memory) · [HTTP API (中文)](server/README.md) · [Report an issue](https://github.com/ventpx/Transio/issues/new/choose)

![Capture toolbar with text recognition, translation, arrow styles, a color wheel, and a 5 px stroke](docs/images/capture-toolbar.png)

## Select text or capture a region

| Task | How it works |
| --- | --- |
| Look up a word on a web page | Select text in a supported app and click the translation icon next to it. Choose the main, mini, or fixed window in Settings. |
| Copy an error code from a dialog | Capture the dialog, click **Recognize text locally**, and select just the code in the panel. |
| Translate a single subtitle | Capture the subtitles and click **Translate selection**. For one line, click its highlight in **Original** and choose **Translate**. |
| Share an annotated screenshot | Press **Esc** to close the text panel, add arrows or numbers, pixelate sensitive areas, and copy the image. OCR highlights and translations stay out of the export. |

## Download and install

Each [v0.5.1 release package](https://github.com/ventpx/Transio/releases/tag/v0.5.1) includes the desktop app and a standalone HTTP server. Save your work before a manual upgrade. On Windows, the installer waits for Transio to quit or lets you choose **End task and continue**.

| Platform | Download | Installation |
| --- | --- | --- |
| Windows x64 | [EXE](https://github.com/ventpx/Transio/releases/download/v0.5.1/Transio-v0.5.1-windows-x86_64.exe) | Choose an installation folder. Upgrades default to the current location. |
| macOS 13+ · Apple Silicon | [DMG](https://github.com/ventpx/Transio/releases/download/v0.5.1/Transio-v0.5.1-macos-arm64.dmg) | Drag Transio to Applications, launch it, and open it from the menu bar. |
| Ubuntu / Debian amd64 · glibc 2.39+ | [DEB](https://github.com/ventpx/Transio/releases/download/v0.5.1/Transio-v0.5.1-linux-x86_64.deb) | Double-click the package or run `sudo apt install ./Transio-v0.5.1-linux-x86_64.deb` in your downloads directory. |

The Windows installer is unsigned. The macOS app uses an ad hoc signature and has not been notarized by Apple. See the [verification instructions](docs/releases.md) and [SHA256SUMS](https://github.com/ventpx/Transio/releases/download/v0.5.1/SHA256SUMS).

**Automatic updates.** If you're on v0.4.0 or earlier, install v0.5.1 manually once. Transio then downloads and verifies stable releases in the background and installs them when you quit. Open **Settings → About** to view progress, choose **Update & Restart**, or disable [automatic updates (中文)](docs/usage.md#自动更新). Linux asks for authorization during installation.

## Getting started

1. **Choose translation providers.** In **Settings → Services**, select a window, enable the providers you want, and arrange their order. Type a query and press **Enter** to translate. Use **Shift + Enter** for a new line.
2. **Enable the selection icon.** In **Settings → General**, turn on **Show icon when text is selected** and save. This works on Windows, macOS, and Linux X11. A query starts when you click the icon. You can exclude individual apps.
3. **Enable screen capture.** In **Settings → Capture**, turn on **Enable capture and annotation** and save. Press **F1** on Windows and Linux or double-tap **⌘** on macOS. Upgrades preserve your existing shortcut. You can reset it here.

> **Google users upgrading to v0.4.0** · Google translation and optional Google language detection now require your own API key. Enable the Cloud Translation API (Basic v2) in your Google Cloud project, enter your key in **Settings → Services → Google**, and save. Charges may apply. Transio skips Google translation requests when the key is missing. [Provider setup (中文)](docs/usage.md#词典与翻译服务)

### Default shortcuts

| Action | Windows / Linux default | macOS default |
| --- | --- | --- |
| Open the input window | Alt + A | ⌥A |
| Translate selected text | Alt + D | ⌥D |
| Translate a screenshot | Alt + S | ⌥S |
| Capture text and copy it | Alt + Shift + S | ⌥⇧S |
| Capture and annotate (opt-in) | F1 | Double-tap ⌘ |

In **Capture & Annotate**, you decide when to run OCR or translation. For immediate screenshot translation, use **Alt + S** or **⌥S**. On Windows, the icon depends on the app exposing selected text. It may be unavailable in password fields and restricted windows.

On macOS, grant Accessibility permission to read selections and Screen Recording permission to take screenshots. On Wayland, the desktop portal manages global shortcuts. See [system integration (中文)](docs/usage.md#系统集成).

## Translation, dictionaries, and review

- **Compare translations.** Choose providers and their order separately for the main, mini, and fixed windows. Use the mini window for quick dictionary lookups and the main window to compare translations from Youdao and Google.
- **Look up words offline.** Load MDX dictionaries with linked entries and illustrations from companion MDD files. On macOS you can also search system dictionaries.
- **Read text in images.** Capture the screen, open an image, or paste one from the clipboard. [OCR Preview (中文)](docs/usage.md#ocr-预览) runs locally. Compare detected regions with the original image, copy text, or send a selection for translation.
- **Work with language models.** Connect to a local Ollama instance or an OpenAI-compatible endpoint for streaming translation, sentence analysis, and rewriting. You can [choose a model for each provider (中文)](docs/models.md).
- **Review vocabulary.** Manage history and favorites, keep a local vocabulary notebook, or add cards to Anki through AnkiConnect.

**Offline use.** Online translation sends the source text to the providers you enable. Cloud OCR sends the image to your chosen provider. For offline use, disable online providers, load a local dictionary, and set language detection and OCR to run locally. Download any Ollama models in advance.

## Capture and annotate

Choose **Capture & Annotate** from the system tray or menu bar. Click a window or drag to select a region, then choose an action on the toolbar.

- **Recognize text locally.** Click a highlighted line to focus on it. Choose **All text** to return to the full result. Copy everything or select a passage in the panel and press **Ctrl + C** or **⌘C**.
- **Translate selection.** Transio uses the current target language and the first available translation provider enabled for the main window. Switch between **Original** and **Translate** to copy either version. Press **Esc** to return to annotation.

OCR reads the original image. Text covered by pixelation may still be recognized. Before using an online translation service, review the source text or leave sensitive areas outside the selection.

### Edit and export

- **Regions and scrolling capture.** Click a window or drag to select a region, then resize it using the corners or edge handles. For long pages, start scrolling capture before annotating and scroll inside the selection. Scrolling capture supports Windows, macOS, and Linux X11.
- **Annotations and colors.** Draw arrows, solid or dashed lines, rectangles, and ellipses. Add text, numbers, highlights, or pixelation. New annotations use a 5 px base stroke. Click the thickness value to reset it. Click the color wheel for a custom color. With the magnifier visible, press C to copy RGB or Shift + C to copy HEX.
- **Style and export.** Adjust corners, padding, shadows, and backgrounds. Copy the result, save a PNG, or pin the image in place. Search and star previous captures. Uploads are off by default. To send an image, configure your own HTTPS endpoint and click Upload.

## Performance and memory

Transio draws the interface on the CPU with iced and tiny-skia. The editor scales large previews as needed and exports at the original resolution. Undo tracks changes to annotations and selection geometry. On Windows, hiding the translation window releases drawing buffers while keeping your input and translations.

**Windows measurements.** We tested a local release build on a single 2880 × 1800 display. In one session, we started Transio in the tray, ran 45 selection translations in quick succession, then captured, annotated, and exported 12 regions.

| Stage in the same process | Total working set | Private working set |
| --- | ---: | ---: |
| Tray startup, before opening the main window | 24.0 MiB | 4.2 MiB |
| Translation window hidden after 45 queries | 48.3 MiB | 9.3 MiB |
| About 3 seconds after closing the last capture | 69.7 MiB | 9.9 MiB |
| About 30 seconds after closing the last capture | 49.9 MiB | 9.9 MiB |

The total working set includes shared pages. The private working set is the portion exclusive to Transio. The total working set peaked at **144.7 MiB** in this run. The test used a local mock translation service and replaced screen contents with a fixed pattern after native capture. Each 2160 × 1170 region was exported up to the point where the PNG was ready. Measurements cover the desktop process only and exclude clipboard writes, OCR, and external models. Results vary with hardware, region size, and content.

Scrolling capture stitches up to 100 frames and limits the canvas to 256 MiB. The source image, previews, and other data use additional memory.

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
