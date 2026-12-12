# Easydict 桌面迁移验收表

参考版本为 Git `26769069`。目标是三端独立 Rust 桌面应用，界面默认 CPU 绘制。原版使用 Swift 和 Objective-C，不能按单一语言扫描行数推算应用完成率。

## 用户路径

| 路径 | 当前实现与验证 | 仍需验收 |
| --- | --- | --- |
| 查询窗口、语言、并发结果与取消 | iced + tiny-skia。macOS 中文深色和 Ubuntu X11 英文浅色实际键盘查询。支持置顶、语言交换和逐块显示 | 主窗口之外的设置页、迷你窗口、各缩放和输入法、Windows 桌面 |
| 本地词典 | MDX 词形和重定向、启停、排序、MDD 插图与内部链接、macOS 系统词典 | 商业大型词典、MDD 音频和词典特定 HTML/CSS |
| 在线翻译 | Google、有道、Ollama、自定义 OpenAI、DeepL 和 [其他服务](services/src/catalog.rs)。有道词条实测可用，Google 测试中出现 HTTP 429 | 原版有道网页翻译与词条合并、未覆盖的 CLI 服务、付费接口实测 |
| 本地翻译 | Ollama 卡片标明模型，macOS 支持快捷指令 | 本地模型端到端、macOS Translation.framework 和离线语言包 |
| 截图、图片 OCR 与朗读 | macOS Vision 和 Ubuntu Tesseract 均识别测试图。WinRT OCR 带 Tesseract 回退。各端有选区截图和系统语音接口 | 分栏、诗词、竖排合并、多屏缩放和系统权限 |
| 划词与系统入口 | X11 选区图标、焦点保持与点击查询通过。macOS 在运行中打开 URL，macOS/Linux 冷启动与二次进程转发通过 | Windows 桌面、macOS 划词权限、Wayland 合成器、托盘兼容性 |
| 设置、历史、收藏、生词本、Anki | 独立数据目录，历史和收藏兼容原版 CSV 列，JSONL 生词本。Linux 点击 Anki 后，本地测试接收端验证了 v6 请求 | 原版偏好和数据自动迁移、真实 Anki 客户端、完整字段预览与设置布局 |
| 本地 HTTP | 原版 Vapor 十条请求回放通过。另有本机词典、语言识别、翻译、OCR 和测试上游 SSE 验证 | 真实 LLM SSE、句子分析模式、具名系统词典 |
| 安装、更新与发布 | macOS ARM64、Windows x64、Linux x64 和 ARM64 开发包。三系统原生 CI 定义 | Windows 原生运行、自动更新、发行签名和安装卸载验收 |

## Rust Anything

以原应用源码和可重复请求为对照，当前四个独立行为 gate 均通过。下表按各自范围计数。验证脚本见 [运行说明](README.md)。

| 对照范围 | 结果 |
| --- | --- |
| Swift MDict 摘要、词形、查询和 MDD 资源 | 934 / 934 |
| Swift 流式查询窗口的增长阶段和高度 | 919 / 919 |
| Swift OCR 文本清理，含网址、小数、混合标点 | 407 / 407 |
| Swift Anki 字段替换与 HTML 转义 | 364 / 364 |
| 4 个服务的语言标签，按输入语言比较 | 54 / 54 |
| 原版中文 HTTP 录制的状态码、响应头与内容 | 10 / 10 |

根目录的 `rust-anything obligations . --check` 仍报告 38 个阻塞项。其中 32 个条目未在工具的整应用清单中关联录制（含 7 个用于录制的 Swift 适配器导出），另有 6 个类别待人工确认。单独脚本在临时目录中构建与回放，未对整应用清单作豁免。工具自动扫描覆盖 Swift 的部分导出，未统计完整 Objective-C 与窗口行为。

## Swift 单元清单

下表来自 `rust-anything analyze Easydict/Swift --lang swift --json`，路径相对 `Easydict/Swift`。其他源码清单可用 `git ls-files "Easydict/**/*.m" "Easydict/**/*.mm" "Easydict/**/*.swift"` 获取。自动分析的 ready/caution/keep/blocked 衡量原代码的可桥接性。每个单元须有自身对照证据才能完成。

| 参考单元 | 工具评估 | 整单元验收 |
| --- | --- | --- |
| `Feature/ActionManager/` | keep | 待验 |
| `Feature/AnkiConnect/` | caution | 模板已对照，真实制卡待验 |
| `Feature/Configuration/` | caution | 待验 |
| `Feature/DefaultAPIKeys/` | ready | 待验 |
| `Feature/HTTPServer/QueryService+Extension/` | caution | 待验 |
| `Feature/HTTPServer/Vapor/` | blocked | 十条 HTTP 录制已回放，完整路由行为待验 |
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
| `Service/Apple/AppleLanguageDetector/` | caution | 待验 |
| `Service/Apple/AppleOCREngine/` | keep | 文本清理已对照，版面分析待验 |
| `Service/Apple/AppleOCREngine/Model/` | caution | 待验 |
| `Service/Apple/AppleOCREngine/View/` | keep | 待验 |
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
| `Service/DeepL/` | keep | 待验 |
| `Service/DeepSeek/` | ready | 待验 |
| `Service/Dictionary/AppleDictionary/` | keep | 待验 |
| `Service/Dictionary/DictionaryRendering/` | keep | 待验 |
| `Service/Dictionary/MDict/` | keep | MDict 的选定行为已通过 gate，其他路径待验 |
| `Service/Dictionary/MDict/MDictReader/` | caution | MDict 的选定行为已通过 gate，其他路径待验 |
| `Service/Doubao/` | keep | 待验 |
| `Service/Gemini/` | ready | 待验 |
| `Service/GitHubCopilot/` | caution | 待验 |
| `Service/Google/` | caution | 待验 |
| `Service/Groq/` | keep | 待验 |
| `Service/LLMCLI/` | caution | 待验 |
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
| `View/SettingView/` | keep | 待验 |
| `View/SettingView/Tabs/Model/` | ready | 待验 |
| `View/SettingView/Tabs/ServiceConfigurationView/` | keep | 待验 |
| `View/SettingView/Tabs/TabView/` | keep | 待验 |
| `View/SettingView/Tabs/View/` | keep | 待验 |
| `View/Window/` | keep | 待验 |
