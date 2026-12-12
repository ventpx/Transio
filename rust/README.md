# Transio 桌面版

Transio 通过 iced 的 tiny-skia 软件后端绘制界面，再由 softbuffer 把像素提交给系统窗口。

## 本地运行

使用当前稳定 Rust 工具链，在仓库根目录执行：

```sh
cargo run --locked --manifest-path rust/Cargo.toml -p transio-desktop
```

应用内的列表可使用滚轮或触控板滚动，快捷操作菜单提供滚动位置提示。系统查询链接使用 `transio://query?text=hello`。

输入词或句子，选择翻译方向，按 Enter 或点击「查询」。Shift+Enter 换行。查询按钮左侧的垃圾桶可清空原文和结果。点击「粘贴」沿用通用设置中的粘贴查询偏好。自动检测和自动选择会在查询后显示实际使用的语言。点击输入区下方的服务摘要，可直接配置当前窗口。

点击窗口右上角的「…」或按 ⌘/ 打开快捷操作菜单，使用 ↑、↓ 选择，Enter 执行，Esc 关闭。⌘, 打开设置，⌘F 在「服务」和「收藏」页聚焦搜索框。Windows/Linux 使用 Ctrl 替代 ⌘。在服务页启用翻译服务、添加本地词典并设置查询顺序。可以选择本地 MDX 词典。Ollama 需要已经启动的本地服务和已下载的模型。有道、Google 以及其他在线服务需要网络，部分提供商需要自己的密钥。

## 窗口与数据

- 在查询窗口按 ⌘1、⌘2、⌘3 打开主窗口、迷你窗口和固定窗口。Windows/Linux 使用 Ctrl。设置的「服务」页可以分别指定三个窗口的服务及结果顺序。
- ⌘, 打开设置。⌘1 到 ⌘8 切换设置页，⌘S 保存，Esc 放弃当前草稿。快捷键页可以修改系统热键。Option+Shift+S 静默截图识别后复制文字，不改变当前查询。
- 在「设置 → 高级 → 导入数据」中选择 plist 文件。macOS 上可以按 ⌘⇧I 浏览偏好设置目录。确认后保存，应用会按查询文本去重合并历史和收藏。密钥、服务地址和可执行命令需另行配置。
- macOS 的「翻译并替换」与「润色并替换」默认停用。先启用支持流式响应的模型，再在快捷键页为各操作选择服务、设置按键并保存。执行时所选文字会交给该服务。应用仅在原编辑器仍允许写入、焦点及选区未变时一次性写入处理结果。
- 「高级」中的 OCR 默认在本机进行。显式切换到在线引擎后，所选图像会发送到相应服务。选择 Ollama 或 OpenAI 时请先配置支持图像输入的模型。HTTP 接口的 OCR 仍使用本机引擎。

## OCR 预览

在查询窗口按 ⌘⇧O（Windows/Linux 用 Ctrl+Shift+O），或在托盘点「OCR 预览」。拖入图片、打开本机文件、框选截图或读取剪贴板图片。预览始终使用本地 OCR。首次识别可能需要等待系统准备模型。

左栏显示图片、识别框和实际引擎。用滚轮缩放，拖动图片平移，拖动竖向分隔线调整三栏宽度。中栏按阅读顺序列出分区，右栏显示合并结果。点中栏条目或按 ⌘1 至 ⌘8 高亮对应区域。竖排重排时仅展示原图，避免把重排后的坐标画到错误位置。点「选取」或按 ⌘T 进入只读文本视图。拖选后点「复制」或按 ⌘R 将选中内容送入固定翻译窗口。没有选区时使用全文。Windows/Linux 请用 Ctrl 替代 ⌘。Esc 关闭预览。

应用未运行时，也可以从仓库根目录用样例图片启动预览。

```sh
cargo run --locked --manifest-path rust/Cargo.toml -p transio-desktop -- --ocr-preview rust/platform/tests/fixtures/english.png
```

macOS 优先使用 Vision。高精度模型首次加载可能超时，应用会尝试快速识别或已安装的本地 Tesseract。快速模式主要适用于拉丁文字。若需要中文回退，请安装 Tesseract 和 `chi_sim` 或 `chi_tra`，预览底部会显示识别引擎。应用包不包含 Tesseract 和语言包。

## 查询与生词本

- 「通用」中的语种识别默认只使用本机。主动选择百度或 Google 优化后，来源语言为自动且本机结果不属于中英文、系统偏好或首选语言时，将发送最多 73 个 UTF-16 代码单元给所选服务。失败后保留本机判断。

- Alt+A 打开输入窗口，Alt+D 翻译选区，Alt+S 截图识别。macOS 使用 Option 键。快捷键冲突在快捷键页显示。
- 可在通用设置中打开划词图标。macOS、Windows 和 X11 会在系统选区变化后显示图标，点击后查询。Wayland 使用热键或托盘菜单。
- 把 MDX、配套 MDD 拖入查询窗口可进入词典导入设置。拖入图片会启动 OCR 和查询。本地词典显示 MDX 文件名，支持同目录的 MDD 插图与词条链接。Ollama 的结果卡显示配置的模型名。要完全离线查询，请先关闭在线服务。
- 可开启历史记录和设置生词本目录。收藏与历史页面可以导入符合格式的 CSV，按查询文本去重。生词本按结果追加到 words.jsonl。Anki 页可配置 AnkiConnect 地址、牌组、笔记类型和字段模板，启用后在结果卡点击“添加到 Anki”。
- API 密钥默认在当前会话中使用。通过服务页的保存、读取和移除按钮管理系统凭据库。自定义 OpenAI 密钥与目标地址绑定。
- 内置 HTTP 服务和独立命令行服务的用法见 [HTTP 接口](server/README.md)。

## 系统集成

| 功能 | macOS | Windows | Linux |
| --- | --- | --- | --- |
| 本地词典 | MDict、系统已启用的 Apple 词典 | MDict | MDict |
| 本地模型翻译 | Ollama | Ollama | Ollama |
| 图片 OCR | Vision | Windows OCR 与已安装语言包。便携 .exe 可用 Tesseract 识别 | Tesseract 与对应语言包 |
| 框选屏幕 | 系统屏幕捕捉权限 | 选择虚拟桌面上的区域 | KDE Spectacle、GNOME Screenshot、wlroots 的 slurp + grim，或 X11 的 ImageMagick import |
| 读取选区 | 辅助功能权限、源应用提供选区 | Windows UI Automation 文本控件 | Wayland 的 wl-clipboard 或 X11 的 xclip |
| 本地朗读 | 系统语音 | Windows SAPI 语音 | espeak-ng |

macOS 的系统翻译通过名为 `Transio Translate` 的快捷指令运行。可以安装[翻译快捷指令模板](https://www.icloud.com/shortcuts/776f8a1d8e43471885e8a505eb9a9deb)，在「快捷指令」中将名称改为 `Transio Translate`，确认操作内容并授权运行。快捷指令接收源语言、待翻译的文本和目标语言。未配置时仍可使用本地词典或其他翻译服务。

Windows/Linux 的本地引擎使用各自安装的词典和模型。Linux 发行版可能还需要安装字体、桌面 portal 和与显示会话对应的库。Ubuntu X11 验证环境使用 libxcursor1、libxrandr2、libxi6、libxkbcommon-x11-0、libx11-xcb1、libxcb-shm0、fonts-noto-cjk、xclip 和 tesseract-ocr。

## 验证

在仓库根目录执行：

```sh
cargo fmt --manifest-path rust/Cargo.toml --all --check
cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --locked --manifest-path rust/Cargo.toml --workspace
```

Windows 便携版可安装 Tesseract 和所需语言包，程序会查找标准安装目录或 PATH。系统 OCR 有独立的运行测试，测试图是一张印有 “Translation practice” 的图片。需要本机相应的英文识别引擎与语言包。

```sh
cargo test --manifest-path rust/Cargo.toml -p transio-platform --test recognition -- --ignored
```

## 打包

在目标系统上从仓库根目录执行 `cargo build --locked --release --workspace --manifest-path rust/Cargo.toml`。随后可用以下命令打包，按目标选择一行。

```sh
python3 rust/packaging/package.py --target macos --binary rust/target/release/Transio --server rust/target/release/transio-server --output rust/dist/Transio-macos.zip
python3 rust/packaging/package.py --target linux --binary rust/target/release/Transio --server rust/target/release/transio-server --output rust/dist/Transio-linux.tar.gz
python rust/packaging/package.py --target windows --binary rust/target/release/Transio.exe --server rust/target/release/transio-server.exe --output rust/dist/Transio-windows.zip
```

- macOS 开发包内的 `Transio.app` 使用本地 ad-hoc 签名，包含适配普通和 Retina 屏幕的应用图标。
- Linux 解压后运行 `./transio`。使用桌面入口时，将 `transio` 放入 PATH，将 `transio.desktop` 放入 `~/.local/share/applications/`，将 `transio.png` 放入 `~/.local/share/icons/hicolor/512x512/apps/`。
- Windows 解压后双击 `Transio.exe`。要启用 `transio://` 链接，在解压目录的 PowerShell 中运行 `./Register-Transio.ps1`。移动或移除应用前运行 `./Register-Transio.ps1 -Unregister`。脚本只操作当前用户的注册项。
