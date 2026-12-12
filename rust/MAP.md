# Easydict 桌面迁移验收表

参考版本为 [tisfeng/Easydict 26769069](https://github.com/tisfeng/Easydict/tree/26769069d631e93e16e55145f4f6dc96a4149404)。桌面和本地服务均由 Rust 独立构建。原版 Swift 和 Objective-C 工程用于复核。以下记录截至 2026-12-12。

## 用户路径

| 路径 | 已实现和已验证 | 待处理或待验收 |
| --- | --- | --- |
| 查询与设置 | iced、tiny-skia、softbuffer。macOS 打包版打开主窗口、迷你窗口、固定窗口和八个设置页。独立编辑、分窗口服务顺序、取消、置顶、失焦隐藏、增长和主题切换 | 每一页与原版的像素对照、输入法组合文字、多屏和各种缩放 |
| 本地词典 | MDX 词形与重定向、MDD 图片、音频、锚点和内部链接，部分 HTML 与样式。macOS 可选具名系统词典，测试缺失词典不会错误回退 | 不执行词典 JavaScript。复杂样式、商业词库及全部音频格式仍需逐个核对 |
| 在线翻译 | Google、有道网页翻译与词典实测通过。[服务目录](services/src/catalog.rs) 支持额外 API 和命令行模型，CLI 消息及提示词有独立对照 | DeepL 网页返回 HTTP 429。需凭据的服务、已登录 CLI 和全部错误路径未逐一实测 |
| 本地翻译 | 本地 Ollama 真实文本模型完成桌面查询和 HTTP 流式响应。卡片标出实际模型或词典 | 本机没有安装原版翻译快捷指令。尚未在 Rust 直接调用 Translation.framework 或验证离线语言包 |
| 截图与 OCR | macOS Vision 实测英文、中文竖排。布局与清理对照通过。支持三栏本机预览、图片、剪贴板、截图、静默复制、二维码、列与行合并。Linux 用 Tesseract，Windows 用 WinRT 或 Tesseract | 有道匿名 OCR 返回 401。智云图片服务和视觉模型需有效凭据或模型。支持调宽、缩放和选区操作。Vision 初始化可能超时，快速模式和可选 Tesseract 的识别率有差异 |
| 划词及替换 | macOS 辅助功能读取测试窗口的两次选区变化。独立测试编辑器中写入选区成功，选区中途改变会取消写入。支持排除应用、托盘、快捷键和链接 | 替换限支持写入的 macOS 选区，不模拟粘贴，全局快捷键到真实模型再写回的完整路径待验。其他应用和 Wayland 合成器须在目标环境验收 |
| 数据与集成 | 独立配置目录。隔离的二进制 plist 偏好和收藏导入实测通过。支持 CSV、JSONL、Anki 模板与预览。临时 Anki 客户端实测字段读取、制卡与重复拒绝 | 未触碰现用资料库。旧配置按允许清单导入。不可从 plist 迁入密钥和服务地址 |
| 本地 HTTP | 原版 Vapor 29 条录制及参数、解码、表单边界对照通过。具名 Apple 词典和 Ollama SSE 另有实测，支持句子分析等模式 | 全路由、失败分支、生产负载及全部上游待验 |
| 系统与打包 | macOS ARM64 开发包签名及启动通过。Windows x64、Linux x64 交叉编译和三端 Clippy 通过。可手动检查新版本，支持 macOS 登录启动 | 这版尚未在 Windows/Linux 原生桌面复验。发行签名、公证、自动安装更新和真实安装卸载未完成 |

## Rust Anything

下表各组按独立的输入和比较范围计数。前九组共 6,629 个录制用例，均通过精确比较。另有两组应用回放。复查步骤见 [运行说明](README.md)。

| 对照范围 | 匹配数 |
| --- | --- |
| MDict 摘要、词形、查询和 MDD 资源 | 962 / 962 |
| 流式查询窗口的增长阶段和高度 | 919 / 919 |
| OCR 文本清理，含网址、小数、混合标点 | 407 / 407 |
| OCR 几何、行列和诗词判定 | 1,117 / 1,117 |
| Apple 语言标签与识别语言顺序 | 1,024 / 1,024 |
| 窗口和翻译服务配置键 | 560 / 560 |
| Anki 字段替换与 HTML 转义 | 364 / 364 |
| CLI 消息和线程隔离 | 837 / 837 |
| 聊天与视觉提示词 | 439 / 439 |
| 四个服务的语言标签回放 | 54 / 54 |
| 原版中文 HTTP 的状态码、响应头与内容 | 29 / 29 |
| 临时录制的 queryType、请求解码和 multipart | 19 / 19、79 / 79、60 / 60 |

旧版 10 条 HTTP 回放也通过，与 29 条录制有重叠。15 个桥接单元共 945 条原生录制，用于跟踪根清单，同样存在覆盖重叠。各组不可简单相加计算独立场景数。

[原始 38 项核查记录](OBLIGATIONS.md) 给出逐项对应关系。在完整原版工程中运行 `rust-anything obligations . --check` 还剩 **2 项**。按用户选择保留 `/translate` 的 MissingService 和 Ollama 两个动态错误。两条请求已与原版回放一致。6 类人工核查、3 条人工关联，未添加豁免。Swift 扫描不能枚举全部方法、Objective-C 入口或 GUI 交互。5.3.1 的默认 map 没有列出此混合工程的可迁移单元，保留下方显式 Swift 扫描结果。

## Swift 单元清单

下表来自 `rust-anything analyze Easydict/Swift --lang swift --json`，路径相对 `Easydict/Swift`。其他源码清单可用 `git ls-files "Easydict/**/*.m" "Easydict/**/*.mm" "Easydict/**/*.swift"` 获取。自动分析的 ready/caution/keep/blocked 衡量原代码的可桥接性。每个单元须有自身对照证据才能完成。

| 参考单元 | 工具评估 | 整单元验收 |
| --- | --- | --- |
| `Feature/ActionManager/` | keep | 原选区写入与变更取消已验，真实模型全流程待验 |
| `Feature/AnkiConnect/` | caution | 模板、预览和真实 AnkiConnect 制卡已验 |
| `Feature/Configuration/` | caution | 键名和隔离样例导入已验 |
| `Feature/DefaultAPIKeys/` | ready | 待验 |
| `Feature/HTTPServer/QueryService+Extension/` | caution | 待验 |
| `Feature/HTTPServer/Vapor/` | blocked | 已核对 6 条路由、注册表与 HTTP 用例，真实上游仍需逐个验收 |
| `Feature/Localization/` | keep | 待验 |
| `Feature/Markdown/` | keep | 待验 |
| `Feature/OCR/` | ready | 待验 |
| `Feature/Screenshot/Screencapture/` | keep | 待验 |
| `Feature/Screenshot/Screenshot/` | keep | 待验 |
| `Feature/Shortcut/Model/` | caution | 待验 |
| `Feature/Shortcut/View/` | keep | 待验 |
| `Feature/VocabularyNotebook/` | ready | 待验 |
| `Model/` | keep | 待验 |
| `Service/AITool/` | ready | 待验 |
| `Service/Ali/` | keep | 待验 |
| `Service/Antigravity/` | caution | 待验 |
| `Service/Apple/` | keep | 待验 |
| `Service/Apple/AppleLanguageDetector/` | caution | 英文和法文样本已验 |
| `Service/Apple/AppleOCREngine/` | keep | 清理、布局规则、竖排样例已验，完整预览待验 |
| `Service/Apple/AppleOCREngine/Model/` | caution | 待验 |
| `Service/Apple/AppleOCREngine/View/` | keep | 三栏预览、色块与联动高亮已实现，细节待验 |
| `Service/Apple/AppleOCREngine/ViewModel/` | ready | 待验 |
| `Service/Apple/AppleSpeechService/` | ready | 待验 |
| `Service/Apple/AppleTranslation/` | keep | 待验 |
| `Service/Baidu/` | keep | 待验 |
| `Service/Bing/` | keep | 待验 |
| `Service/BuiltInAI/` | ready | 待验 |
| `Service/Caiyun/` | keep | 待验 |
| `Service/Claude/` | caution | 待验 |
| `Service/ClaudeCode/` | caution | 待验 |
| `Service/Codex/` | caution | 待验 |
| `Service/CustomOpenAI/` | ready | 待验 |
| `Service/DeepL/` | keep | 网页限流，付费服务未实测 |
| `Service/DeepSeek/` | ready | 待验 |
| `Service/Dictionary/AppleDictionary/` | keep | 具名查询和空结果已验 |
| `Service/Dictionary/DictionaryRendering/` | keep | 待验 |
| `Service/Dictionary/MDict/` | keep | MDict 的选定行为已通过 gate，其他路径待验 |
| `Service/Dictionary/MDict/MDictReader/` | caution | MDict 的选定行为已通过 gate，其他路径待验 |
| `Service/Doubao/` | keep | 待验 |
| `Service/Gemini/` | ready | 待验 |
| `Service/GitHubCopilot/` | caution | 待验 |
| `Service/Google/` | caution | 实时样例通过 |
| `Service/Groq/` | keep | 待验 |
| `Service/LLMCLI/` | caution | 消息与隔离已对照，真实账户待验 |
| `Service/MiniMax/` | ready | 待验 |
| `Service/Model/` | keep | 待验 |
| `Service/Model/Storage/` | caution | 待验 |
| `Service/NiuTrans/` | keep | 待验 |
| `Service/Ollama/` | ready | 待验 |
| `Service/OpenAI/` | keep | 待验 |
| `Service/Qianfan/` | ready | 待验 |
| `Service/TokenHub/` | ready | 待验 |
| `Service/Volcano/` | caution | 待验 |
| `Service/Youdao/` | keep | 待验 |
| `Service/Youdao/Model/` | ready | 待验 |
| `Service/Zhipu/` | keep | 待验 |
| `Utility/` | ready | 待验 |
| `Utility/AppPathManager/` | ready | 待验 |
| `Utility/Appearance/` | keep | 待验 |
| `Utility/AppleScript/` | caution | 待验 |
| `Utility/Bridging/` | ready | 待验 |
| `Utility/ChineseGenre/` | caution | 待验 |
| `Utility/ChineseGenre/Models/` | ready | 待验 |
| `Utility/Constants/` | ready | 待验 |
| `Utility/DeviceInfo/` | ready | 待验 |
| `Utility/Environment/` | ready | 待验 |
| `Utility/EventMonitor/Core/` | keep | 待验 |
| `Utility/EventMonitor/Engine/` | keep | 待验 |
| `Utility/EventMonitor/Model/` | ready | 待验 |
| `Utility/EventMonitor/UI/` | keep | 待验 |
| `Utility/EventMonitor/Utilities/` | ready | 待验 |
| `Utility/EventMonitor/Workflow/` | keep | 待验 |
| `Utility/Extensions/Array/` | ready | 待验 |
| `Utility/Extensions/Binding/` | keep | 待验 |
| `Utility/Extensions/Bundle/` | ready | 待验 |
| `Utility/Extensions/CharacterSet/` | ready | 待验 |
| `Utility/Extensions/Color/` | keep | 待验 |
| `Utility/Extensions/Data/` | ready | 待验 |
| `Utility/Extensions/Defaults/` | ready | 待验 |
| `Utility/Extensions/Dictionary/` | ready | 待验 |
| `Utility/Extensions/Double/` | ready | 待验 |
| `Utility/Extensions/Encodable/` | ready | 待验 |
| `Utility/Extensions/Image/` | keep | 待验 |
| `Utility/Extensions/Int/` | ready | 待验 |
| `Utility/Extensions/NSAttributedString/` | keep | 待验 |
| `Utility/Extensions/NSButton/` | keep | 待验 |
| `Utility/Extensions/NSMenu/` | keep | 待验 |
| `Utility/Extensions/NSWindow/` | keep | 待验 |
| `Utility/Extensions/Notification/` | ready | 待验 |
| `Utility/Extensions/OrderedDictionary/` | ready | 待验 |
| `Utility/Extensions/Others/` | ready | 待验 |
| `Utility/Extensions/Pasteboard/` | keep | 待验 |
| `Utility/Extensions/Regex/` | caution | 待验 |
| `Utility/Extensions/String/` | keep | 待验 |
| `Utility/Extensions/Task/` | ready | 待验 |
| `Utility/Extensions/URL/` | ready | 待验 |
| `Utility/Extensions/UserDefaults/` | ready | 待验 |
| `Utility/Extensions/View/` | keep | 待验 |
| `Utility/Logging/` | caution | 待验 |
| `Utility/SystemUtility/` | caution | 待验 |
| `Utility/Views/` | keep | 待验 |
| `View/` | keep | 待验 |
| `View/AcknowListView/` | keep | 待验 |
| `View/MenuView/` | keep | 待验 |
| `View/SettingView/` | keep | 八个设置页已打开，完整视觉与交互对照待验 |
| `View/SettingView/Tabs/Model/` | ready | 待验 |
| `View/SettingView/Tabs/ServiceConfigurationView/` | keep | 待验 |
| `View/SettingView/Tabs/TabView/` | keep | 待验 |
| `View/SettingView/Tabs/View/` | keep | 待验 |
| `View/Window/` | keep | 主、迷你与固定窗口已打开，多屏和缩放待验 |

## 2026-12-12 本轮认领记录

以下四组均已完成本轮录制与对照。两条待确认关联见上方清单。

- 11:15 +08 claimed by desktop-root — rust/desktop、rust/platform、rust/verification、rust/ra-keys-*、rust/ra-log*、rust/ra-script*、rust/ra-viewport、rust/ra-clean，UI 与配置、日志和系统桥接。
- 11:15 +08 claimed by mdict-ledger — rust/mdict、rust/ra-mdict-*，词典管理、摘要、四项适配器、日志桩和错误路径。
- 11:15 +08 claimed by service-ledger — rust/services、rust/ra-service-*，Claude Code、ChatMessage、Volcano。
- 11:15 +08 claimed by http-ledger — rust/server、rust/app-cases、rust/ra-http-*，Vapor 的两项导出、四个错误路径。
