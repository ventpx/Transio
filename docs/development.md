# 开发与打包

[返回项目首页](../README.md) · [标签发布 / Tagged releases](releases.md) · [使用指南](usage.md) · [HTTP 接口](../server/README.md)

以下命令均在仓库根目录执行。使用稳定版 Rust 工具链，安装 `rustfmt` 和 `clippy` 组件。打包和桌面集成测试还需要 Python 3。

## 构建环境

- **macOS** 安装 Xcode Command Line Tools。应用打包时使用系统的 `iconutil`、`codesign` 和 `hdiutil`。
- **Windows** 使用 MSVC 工具链，安装 Visual Studio Build Tools 的 C++ 桌面开发组件和 Windows SDK。打包安装程序还需要 NSIS 3，可用 `choco install nsis -y` 安装。
- **Linux** 需要桌面窗口和音频相关开发库。以下命令适用于 Ubuntu 24.04，包含 CI 运行桌面测试和英文 OCR 所需的依赖。

```sh
sudo apt-get update
sudo apt-get install -y dpkg-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-dev libx11-xcb-dev libxcb-shape0-dev libxcb-xfixes0-dev libasound2-dev \
  libxcursor1 libxrandr2 libxi6 libxinerama1 fonts-noto-cjk \
  tesseract-ocr tesseract-ocr-eng xvfb xauth dbus-x11
```

## 工作区

| 目录 | 职责 |
| --- | --- |
| `desktop/` | 桌面窗口、设置、快捷键和托盘。使用 iced 和 tiny-skia 在 CPU 上绘制界面，由 softbuffer 显示到系统窗口 |
| `mdict/` | 读取 MDX 词典及 MDD 资源 |
| `platform/` | 系统词典、选区、截图、OCR 和朗读 |
| `services/` | 翻译服务、语言检测、模型调用和 Anki 集成 |
| `server/` | 桌面内置 HTTP 服务和独立的 `transio-server` 程序 |
| `vendor/iced_tiny_skia/` | 本地字体、图标与阴影重绘补丁，保留上游 MIT 许可证 |
| `packaging/` | 各平台的安装包脚本和桌面入口文件 |

工作区默认运行桌面应用。使用测试图片打开 OCR 预览时，请先退出已运行的应用。

```sh
cargo run --locked
cargo run --locked -p transio-desktop -- --ocr-preview platform/tests/fixtures/english.png
```

## 验证

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo test --locked -p iced_tiny_skia --lib
```

系统 OCR 测试需要可用的本机引擎及英文语言包。测试图片中的文字为 “Translation practice”。

```sh
cargo test --locked -p transio-platform --test recognition recognizes_local_english_image -- --ignored
```

### Windows 桌面回归检查

- 在 100%、125%、150% 和 200% 缩放下打开查询窗口的「更多」菜单，反复从首行移动到末行，再关闭菜单。检查悬浮行以外的背景、圆角和阴影是否稳定，关闭后应无残影。
- 在有动态内容的桌面按 Alt+S，确认桌面仍在更新，没有标题栏或画面位移。从不同方向框选已知文字，松开后核对预览范围和翻译结果。选区内不应包含遮罩和边框。
- 在主屏左侧或上方放置不同缩放的副屏，复查跨屏和贴边框选。分别用 Esc、右键和切换应用取消，确认不会启动识别或留下遮罩。再测试静默截图和 OCR 预览的截图入口。

## 构建发行包

在目标系统上构建桌面应用和独立 HTTP 服务。制作指定版本时，在编译与打包两个步骤使用相同的 `TRANSIO_VERSION` 环境变量，例如 `0.2.0-preview.4`。

```sh
cargo build --locked --release --workspace
```

macOS 默认使用临时签名。若要在本机反复安装开发版，建议用 `security find-identity -v -p codesigning` 查看可用的 Apple Development 身份，将所选证书的 SHA-1 指纹设为环境变量 `TRANSIO_MACOS_SIGN_IDENTITY`，后续打包沿用同一身份。首次从临时签名切换到开发签名时，可能需要重新授予录屏和辅助功能权限。指定身份后若签名失败，打包会停止。

按当前系统选择一条打包命令。输出文件位于 `dist/`。

```sh
# macOS
python3 packaging/package.py --target macos --binary target/release/Transio --server target/release/transio-server --output dist/Transio-macos.dmg

# Linux（Ubuntu 24.04 amd64，使用 dpkg-deb）
python3 packaging/package.py --target linux --binary target/release/Transio --server target/release/transio-server --output dist/Transio-linux.deb

# Windows
python packaging/package.py --target windows --binary target/release/Transio.exe --server target/release/transio-server.exe --output dist/Transio-windows.exe
```

应用安装、系统权限与查询链接注册见[使用指南](usage.md)。
