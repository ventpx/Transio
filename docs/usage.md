# Transio 使用指南

[项目首页](../README.md) · [开发与打包](development.md) · [本地 HTTP 服务](../server/README.md)

## 从压缩包启动

- macOS 开发包内的 `Transio.app` 使用本地 ad-hoc 签名，包含适配普通和 Retina 屏幕的应用图标。
- Linux 解压后运行 `./transio`。使用桌面入口时，将 `transio` 放入 PATH，将 `transio.desktop` 放入 `~/.local/share/applications/`，将 `transio.png` 放入 `~/.local/share/icons/hicolor/512x512/apps/`。
- Windows 解压后双击 `Transio.exe`。要启用 `transio://` 链接，在解压目录的 PowerShell 中运行 `./Register-Transio.ps1`。移动或移除应用前运行 `./Register-Transio.ps1 -Unregister`。脚本只操作当前用户的注册项。

系统注册成功后，打开 `transio://query?text=hello` 即可查询 hello。从源码启动请参阅[开发与打包](development.md)。

## 第一次查询

1. 打开「设置 → 服务」，选择窗口，启用需要的翻译服务并调整结果顺序。也可以点击查询窗口输入区下方的服务摘要，直接配置当前窗口。
2. 输入单词或句子，选择翻译方向，按 **Enter** 或点击「查询」。按 **Shift + Enter** 换行。选择「自动检测」或「自动选择」后，查询结果会显示实际使用的语言。
3. 点击「粘贴」可读取剪贴板文字。是否立即查询取决于「通用 → 粘贴后自动查询」。点击查询按钮左侧的垃圾桶可清空原文和结果。

点击右上角的「…」打开快捷操作菜单。用 ↑ 和 ↓ 选择操作，按 Enter 执行，按 Esc 关闭。列表支持滚轮和触控板滚动。

## 常用快捷键

| 操作 | macOS | Windows / Linux |
| --- | --- | --- |
| 打开输入窗口 | ⌥A | Alt+A |
| 翻译选中文字 | ⌥D | Alt+D |
| 截图翻译 | ⌥S | Alt+S |
| 静默截图识别并复制文字 | ⌥⇧S | Alt+Shift+S |
| 在查询窗口打开快捷操作 | ⌘/ | Ctrl+/ |
| 切换主窗口、迷你窗口、固定窗口 | ⌘1、⌘2、⌘3 | Ctrl+1、Ctrl+2、Ctrl+3 |
| 打开 OCR 预览 | ⌘⇧O | Ctrl+Shift+O |
| 打开设置 | ⌘, | Ctrl+, |
| 在服务或收藏页搜索 | ⌘F | Ctrl+F |

在设置窗口中，按 ⌘1 至 ⌘8 切换页面，按 ⌘S 保存，按 Esc 放弃当前草稿。Windows 和 Linux 用 Ctrl 替代 ⌘。「快捷键」页可修改系统热键，并提示冲突。静默截图识别不会改变当前查询。

macOS 菜单栏和 Windows 托盘菜单会在操作右侧显示快捷键。优先显示已注册的全局快捷键，其次显示查询窗口内可用的组合键。修改后保存设置，菜单会同步更新。

在「通用」中开启划词图标后，macOS、Windows 和 X11 会在系统选区变化后显示图标，点击即可查询。Wayland 通过桌面门户申请输入、划词和截图三个全局快捷键，实际按键由桌面环境决定。也可以使用托盘菜单。

macOS 划词翻译需要「辅助功能」权限。看到提示时，点击「打开系统设置…」，在「辅助功能」中开启 Transio。返回后重新选中文字，按 **⌥D** 即可查询。选择「稍后」仍可手动输入或粘贴文本。

## 词典与翻译服务

- **本地词典**　将 MDX 文件和配套的 MDD 文件放在同一目录，拖入查询窗口，按提示导入。结果卡显示 MDX 文件名，支持词条插图和链接。
- **在线翻译**　有道、Google 等服务需要网络，部分服务需要 API 密钥。密钥默认仅用于当前会话，可在「服务」页保存到系统凭据库、读取或移除。自定义 OpenAI 密钥与目标地址绑定。
- **Google 翻译**　相同原文和语言组合的短查询可在 5 分钟内复用结果。缓存仅在内存中保留，最多 32 条，原文超过 256 字节时不缓存。遇到限流时，Google 翻译和 Google 语种识别会暂停新请求，未指定等待时间时默认暂停 30 秒。请按卡片提示的本地时间重试，其他服务仍可使用。
- **本地模型**　先启动 Ollama 并下载模型，再在「服务」页选择模型。结果卡会显示模型名。完全离线使用时请关闭在线服务。
- **语种识别**　默认在本机完成。如果在「通用」中选用百度或 Google 优化，并将源语言设为自动，当本机结果不属于中英文、系统偏好或首选语言时，应用会将原文开头最多 73 个 UTF-16 代码单元发送给所选服务。请求失败时保留本机判断。
- **macOS 原文替换**　「翻译并替换」和「润色并替换」默认关闭。先启用支持流式响应的模型，再在「快捷键」页为各操作选择服务、设置按键并保存。执行时选中文字会交给该服务。仅当原编辑器仍允许写入且焦点、选区未变时，应用才会一次性写入结果。

## 图片识别

将图片拖入查询窗口可识别文字并查询。「高级 → OCR 服务」默认使用本机识别。切换到其他引擎后，应用会将图片发送给所选服务。使用 Ollama 或 OpenAI 时需要支持图像输入的模型。OCR 预览和 HTTP 接口始终在本机识别。

### OCR 预览

在查询窗口按 ⌘⇧O（Windows/Linux 用 Ctrl+Shift+O），或在托盘点「OCR 预览」。拖入图片、打开本机文件、框选截图或读取剪贴板图片。预览始终使用本地 OCR。首次识别可能需要等待系统准备模型。

左栏显示图片、识别框和实际引擎。用滚轮缩放，拖动图片平移，拖动竖向分隔线调整三栏宽度。中栏按阅读顺序列出分区，右栏显示合并结果。点中栏条目或按 ⌘1 至 ⌘8 高亮对应区域。竖排重排时仅展示原图，避免把重排后的坐标画到错误位置。点「选取」或按 ⌘T 进入只读文本视图。拖选后点「复制」或按 ⌘R 将选中内容送入固定翻译窗口。没有选区时使用全文。Windows/Linux 请用 Ctrl 替代 ⌘。Esc 关闭预览。

macOS 优先使用 Vision。高精度模型首次加载可能超时，应用会尝试快速识别或已安装的本地 Tesseract。快速模式主要适用于拉丁文字。若需要中文回退，请安装 Tesseract 和 `chi_sim` 或 `chi_tra`，预览底部会显示识别引擎。应用包不包含 Tesseract 和语言包。

## 历史、收藏与生词本

- 在设置中开启历史记录。收藏与历史页面支持导入 CSV，按查询文本去重。
- 在「设置 → 高级 → 导入数据」中选择 plist 文件。macOS 可按 ⌘⇧I 浏览偏好设置目录。确认并保存后，应用会合并历史与收藏。密钥、服务地址和可执行命令需要另行配置。
- 选择生词本目录后，查询结果会追加到 `words.jsonl`。要制作 Anki 卡片，请配置 AnkiConnect 地址、牌组、笔记类型和字段模板，启用后在结果卡点击「添加到 Anki」。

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

Windows 便携版使用 Tesseract 时，请安装所需语言包。应用会在标准安装目录和 PATH 中查找 Tesseract。
