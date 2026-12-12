# Easydict Rust 桌面版

Rust 版在一个独立进程里运行。查询窗口通过 iced 的 tiny-skia 软件后端绘制，再由 softbuffer 把像素提交给系统窗口。输入、翻译、词典和桌面集成都由这个 Cargo 工作区构建。原版 Swift/Objective-C 应用是迁移对照样本。功能验收状态见 [MAP.md](MAP.md)。

## 本地运行

使用当前稳定 Rust 工具链，在仓库根目录执行：

```sh
cargo run --locked --manifest-path rust/Cargo.toml -p easydict-desktop
```

输入词或句子，选源语言和目标语言，按 Enter 查询。Shift+Enter 换行。通过窗口右上角的快捷操作菜单进入设置，或按 ⌘+,（Windows/Linux 为 Ctrl+,）。在服务页启用翻译服务、添加本地词典并设置查询顺序。可以选择本地 MDX 词典。Ollama 需要已经启动的本地服务和已下载的模型。有道、Google 以及其他在线服务需要网络，部分提供商需要自己的密钥。

## 窗口与原版数据

- 在查询窗口按 ⌘1、⌘2、⌘3 打开主窗口、迷你窗口和固定窗口。Windows/Linux 使用 Ctrl。设置的「服务」页可以分别指定三个窗口的服务及结果顺序。
- ⌘, 打开设置。⌘1 到 ⌘8 切换设置页，⌘S 保存，Esc 放弃当前草稿。快捷键页可以修改系统热键。Option+Shift+S 静默截图识别后复制文字，不改变当前查询。
- 要迁移原版数据，打开「设置 → 高级 → 导入原版 Easydict 数据」，选择 plist。macOS 也可点「读取本机原版」或在该页按 ⌘⇧I。确认待合并数量后保存。导入会修改支持的偏好，并按原文去重合并历史与收藏。不会改写原版文件。密钥、服务地址和可执行命令需另行配置。
- macOS 的「翻译并替换」与「润色并替换」默认停用。先启用支持流式响应的模型，再在快捷键页为各操作选择服务、设置按键并保存。执行时所选文字会交给该服务。应用仅在原编辑器仍允许写入、焦点及选区未变时一次性写入处理结果。
- 「高级」中的 OCR 默认在本机进行。显式切换到在线引擎后，所选图像会发送到相应服务。选择 Ollama 或 OpenAI 时请先配置支持图像输入的模型。HTTP 接口的 OCR 仍使用本机引擎。

## OCR 预览

在查询窗口按 ⌘⇧O（Windows/Linux 用 Ctrl+Shift+O），或在托盘点「OCR 预览」。拖入图片、打开本机文件、框选截图或读取剪贴板图片。预览始终使用本地 OCR。首次识别可能需要等待系统准备模型。

左栏显示图片、识别框和实际引擎。用滚轮缩放，拖动图片平移，拖动竖向分隔线调整三栏宽度。中栏按阅读顺序列出分区，右栏显示合并结果。点中栏条目或按 ⌘1 至 ⌘8 高亮对应区域。竖排重排时仅展示原图，避免把重排后的坐标画到错误位置。点「选取」或按 ⌘T 进入只读文本视图。拖选后点「复制」或按 ⌘R 将选中内容送入固定翻译窗口。没有选区时使用全文。Windows/Linux 请用 Ctrl 替代 ⌘。Esc 关闭预览。

应用未运行时，也可以从仓库根目录用样例图片启动预览。

```sh
cargo run --locked --manifest-path rust/Cargo.toml -p easydict-desktop -- --ocr-preview rust/platform/tests/fixtures/english.png
```

macOS 优先使用 Vision。高精度模型首次加载可能超时，应用会尝试快速识别或已安装的本地 Tesseract。快速模式主要适用于拉丁文字。若需要中文回退，请安装 Tesseract 和 `chi_sim` 或 `chi_tra`，预览底部会显示识别引擎。应用包不包含 Tesseract 和语言包。

## 查询与生词本

- 「通用」中的语种识别默认只使用本机。主动选择百度或 Google 优化后，来源语言为自动且本机结果不属于中英文、系统偏好或首选语言时，将发送最多 73 个 UTF-16 代码单元给所选服务。失败后保留本机判断。

- Alt+A 打开输入窗口，Alt+D 翻译选区，Alt+S 截图识别。macOS 使用 Option 键。快捷键冲突在快捷键页显示。
- 可在通用设置中打开划词图标。macOS、Windows 和 X11 会在系统选区变化后显示图标，点击后查询。Wayland 使用热键或托盘菜单。
- 把 MDX、配套 MDD 拖入查询窗口可进入词典导入设置。拖入图片会启动 OCR 和查询。本地词典显示 MDX 文件名，支持同目录的 MDD 插图与词条链接。Ollama 的结果卡显示配置的模型名。要完全离线查询，请先关闭在线服务。
- 可开启历史记录和设置生词本目录。收藏与历史页面可以导入原版导出的 CSV，按查询文本去重。生词本按结果追加到 words.jsonl。Anki 页可配置 AnkiConnect 地址、牌组、笔记类型和字段模板，启用后在结果卡点击“添加到 Anki”。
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

macOS 的快捷指令翻译依赖原版使用的 [Easydict-Translate-V1.2.0](../docs/user-docs/zh/How-to-use-macOS-system-translation-in-Easydict.md)。Windows/Linux 的本地引擎使用各自安装的词典和模型。Linux 发行版可能还需要安装字体、桌面 portal 和与显示会话对应的库。Ubuntu X11 验证环境使用 libxcursor1、libxrandr2、libxi6、libxkbcommon-x11-0、libx11-xcb1、libxcb-shm0、fonts-noto-cjk、xclip 和 tesseract-ocr。

## 复核迁移

普通构建只需 Rust 源码和资源。整应用检查应在含原版工程的工作树执行。Transio 独立仓库的对照脚本需先按根目录说明准备原版参考源码。

```sh
cargo test --locked --manifest-path rust/Cargo.toml --workspace
cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings
rust-anything analyze . --lang swift --whole-app
rust-anything obligations . --check
```

macOS 上安装 Swift 和 Rust Anything 5.3.1 后，以下命令会从仓库里的 Swift 源码重新构建参考实现，录制样例，并执行 build、diff、gate。Windows 和 Linux 的 Rust 测试可回放仓库中保留的输入和预期输出。

```sh
python3 rust/mdict/verification/verify.py
python3 rust/platform/verification/verify_layout.py
python3 rust/platform/verification/verify_normalizer.py
python3 rust/platform/verification/verify_geometry.py
python3 rust/platform/verification/verify_apple_tags.py
python3 rust/desktop/verification/settings.py
python3 rust/services/verification/cli.py
python3 rust/services/verification/prompts.py
python3 rust/services/verification/anki.py
python3 rust/services/verification/language_tags.py
python3 rust/verification/desktop.py
python3 rust/services/verification/service_ledger.py
python3 rust/mdict/verification/verify_ledger.py
```

[原始 38 项核查记录](OBLIGATIONS.md) 列出每一项的证据。根清单保留两项待确认。完整参考工程准备及 Vapor 实测见 [复核入口](HANDOFF.md)。

Windows 便携版可安装 Tesseract 和所需语言包，程序会查找标准安装目录或 PATH。系统 OCR 有独立的运行测试，测试图是一张印有 “Easy dictionary” 的图片。需要本机相应的英文识别引擎与语言包。

```sh
cargo test --manifest-path rust/Cargo.toml -p easydict-platform --test recognition -- --ignored
```

## 打包

在相应系统构建 `cargo build --locked --release --workspace --manifest-path rust/Cargo.toml`，然后运行 `python rust/packaging/package.py --help`。macOS 包内包含 .app，Windows 包含 .exe，Linux 包含可执行文件、桌面入口与图标。Linux 桌面入口需将可执行文件置于 PATH，并将 desktop 文件和图标装入桌面的应用与图标目录。macOS 开发包使用本地 ad-hoc 签名。

Windows 版解压后双击 easydict-desktop.exe 即可启动。要启用 easydict:// 链接，可在解压目录的 PowerShell 中运行 `./Register-Easydict.ps1`，移动或移除应用前运行 `./Register-Easydict.ps1 -Unregister`。该脚本只操作当前用户的注册项。
