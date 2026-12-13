<p align="center">
  <img src="desktop/assets/Transio-128.png" width="96" height="96" alt="Transio">
</p>

# Transio

Transio 是一款用 Rust 编写的跨平台桌面翻译与词典应用，支持 macOS、Windows 和 Linux。你可以选中文字或框选屏幕区域，在同一个窗口对照多家服务的译文和本地词典的释义。

Transio 的大部分界面设计、交互方式和功能源自 [Easydict](https://github.com/tisfeng/Easydict)。项目使用 [rust-anything](https://github.com/erkamyaman/rust-anything) 完成了初步的 Rust 重构。详见[项目来源与致谢](#项目来源与致谢)。

[使用指南](docs/usage.md) · [本地 HTTP 服务](server/README.md) · [开发与打包](docs/development.md) · [许可证](LICENSE)

[贡献指南 / Contributing](CONTRIBUTING.md) · [提交问题 / New issue](https://github.com/ventpx/Transio/issues/new/choose) · [版本发布 / Releases](docs/releases.md)

## 主要功能

- **翻译与查词**　使用有道、Google 等在线服务，或加载本地 MDX 词典及配套的 MDD 资源。macOS 还可查询系统词典。
- **划词与截图**　通过全局快捷键读取选区、截取屏幕或识别图片文字。在 OCR 预览中核对识别区域，选取需要翻译的段落。
- **多窗口查询**　为主窗口、迷你窗口和固定窗口分别配置服务和结果顺序。例如，迷你窗口只显示词典释义，主窗口对照多家译文。
- **模型辅助阅读**　连接本地 Ollama 或 OpenAI 兼容服务，使用流式翻译、句子分析和润色等功能。
- **生词与复习**　管理历史记录和收藏，将查询结果保存到本地生词本，或通过 AnkiConnect 添加到 Anki。
- **应用集成**　通过 `transio://query?text=hello` 发起查询，或用本地 HTTP 接口调用翻译、语种检测和 OCR。

## 快速开始

安装稳定版 Rust 工具链和[对应平台的构建依赖](docs/development.md)，在仓库根目录启动桌面应用。

```sh
cargo run --locked -p transio-desktop
```

1. 打开「设置 → 服务」，为当前窗口启用翻译服务或添加本地词典。部分在线服务需要 API 密钥。
2. 输入单词或句子，选择目标语言，按 **Enter** 查询。按 **Shift + Enter** 换行。
3. 在其他应用中选中文字，按 **Option + D**（macOS）或 **Alt + D**（Windows / Linux）进行划词翻译。所需权限见[系统集成](docs/usage.md#系统集成)。

**离线使用**　查询内容会发送给已启用的服务。要离线查词，请关闭在线服务，加载本地词典，并将语种识别和 OCR 设为本机处理。使用本地 Ollama 时，请先下载模型并启动服务。

如果只需要 HTTP 接口，可以单独启动服务。默认监听 `127.0.0.1:8080`，请求示例见 [HTTP 接口文档](server/README.md)。

```sh
cargo run --locked -p transio-server
```

## 项目来源与致谢

- **[Easydict](https://github.com/tisfeng/Easydict)** — 感谢 [tisfeng](https://github.com/tisfeng) 和 Easydict 的所有贡献者。Transio 沿用了 Easydict 的大部分 UI 设计、交互流程和功能，包括多窗口查询、划词翻译、截图识别和服务配置。部分服务图标、语言资源和实现也来自该项目，所参考的上游版本为 [`26769069`](https://github.com/tisfeng/Easydict/tree/26769069d631e93e16e55145f4f6dc96a4149404)。
- **[rust-anything](https://github.com/erkamyaman/rust-anything)** — 感谢 [erkamyaman](https://github.com/erkamyaman) 和项目贡献者提供的迁移工具。Transio 在初期使用该工具将 Easydict 的相关实现重构为 Rust，随后继续适配各平台的桌面环境和系统服务。

## 许可证

Transio 采用 [GNU GPL v3.0（GPL-3.0-only）](LICENSE)，保留原作者的版权和许可声明。随项目分发的 `iced_tiny_skia` 补丁沿用上游 MIT 许可证。第三方商标和服务图标归各自权利人所有。
