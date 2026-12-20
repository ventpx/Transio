<p align="center">
  <img src="desktop/assets/Transio-128.png" width="96" height="96" alt="Transio">
</p>

# Transio

**简体中文** · [English](README.en.md)

Transio 是一款用 Rust 编写的桌面翻译、词典和截图工具，支持 Windows、macOS 和 Linux。选中一段文字，就能在同一个窗口对照多家译文和本地词典释义。遇到无法选中的文字，可以框选屏幕进行 OCR，核对后只翻译需要的段落。

[下载最新版](https://github.com/ventpx/Transio/releases/latest) · [使用指南](docs/usage.md) · [性能与内存](#性能与内存) · [HTTP 接口](server/README.md) · [反馈问题](https://github.com/ventpx/Transio/issues/new/choose)

## 下载与安装

[v0.3.0 正式版](https://github.com/ventpx/Transio/releases/tag/v0.3.0) 的安装包均包含桌面应用和独立的 HTTP 服务。升级前请先从托盘或菜单栏退出 Transio。

| 平台 | 安装包 | 安装方式 |
| --- | --- | --- |
| Windows x64 | [EXE · 10.8 MiB](https://github.com/ventpx/Transio/releases/download/v0.3.0/Transio-v0.3.0-windows-x86_64.exe) | 运行安装向导，从开始菜单打开 |
| macOS 13+ · Apple Silicon | [DMG · 19.5 MiB](https://github.com/ventpx/Transio/releases/download/v0.3.0/Transio-v0.3.0-macos-arm64.dmg) | 将 Transio 拖到「应用程序」，启动后从菜单栏打开 |
| Ubuntu / Debian amd64 · glibc 2.39+ | [DEB · 17.6 MiB](https://github.com/ventpx/Transio/releases/download/v0.3.0/Transio-v0.3.0-linux-x86_64.deb) | 双击安装，或在下载目录执行 `sudo apt install ./Transio-v0.3.0-linux-x86_64.deb` |

Windows 安装包未签名，macOS 应用采用临时签名、未经 Apple 公证。下载 [SHA256SUMS](https://github.com/ventpx/Transio/releases/download/v0.3.0/SHA256SUMS) 后，可按[发布指南](docs/releases.md)校验安装包。

## 第一次使用

在「设置 → 服务」中启用翻译服务，或拖入本地 MDX 词典。输入文字后按 **Enter** 查询，按 **Shift + Enter** 换行。部分在线服务需要 API 密钥。

| 操作 | Windows / Linux 默认快捷键 | macOS 默认快捷键 |
| --- | --- | --- |
| 打开输入窗口 | Alt + A | ⌥A |
| 翻译选中文字 | Alt + D | ⌥D |
| 截图翻译 | Alt + S | ⌥S |
| 截图识字并复制 | Alt + Shift + S | ⌥⇧S |
| 截图与标注（需启用） | Ctrl + Shift + 4 | 连按两次 ⌘ |

macOS 划词和截图需要相应的辅助功能和屏幕录制权限。Wayland 的全局快捷键由桌面门户管理。详见[系统集成](docs/usage.md#系统集成)。

## 翻译、查词与复习

- **对照译文**　为主窗口、迷你窗口和固定窗口分别设置服务与排序。例如，划词时用迷你窗口查词，读长句时在主窗口对照有道和 Google 的翻译。
- **离线词典**　支持 MDX 词典、配套的 MDD 插图和词条链接。macOS 还可查询系统词典。
- **图片识字**　从截图、图片文件或剪贴板读取文字。[OCR 预览](docs/usage.md#ocr-预览)在本机识别，可对照原图检查分区、复制文字或将选段送去翻译。
- **模型辅助阅读**　接入本地 Ollama 或 OpenAI 兼容服务，使用流式翻译、句子分析和润色。可按服务[选择模型](docs/models.md)。
- **生词复习**　管理历史和收藏，将查询结果保存到本地生词本，或通过 AnkiConnect 添加到 Anki。

**离线使用**　启用在线翻译时，原文会发送给所选服务。若选择云端 OCR，图片也会发送给对应服务。需要离线处理时，请关闭在线服务，使用本地词典，并将语种识别和 OCR 设为本机处理。使用 Ollama 前需先下载模型。

## 截图与标注

在「设置 → 截图」中打开「启用实验性截图」并保存。通过托盘或菜单栏选择「截图与标注」即可开始。此功能独立于截图翻译，框选时不会自动识字或发起查询。

![截图标注工具栏，展示箭头、直线、虚线、预设色、彩色色轮和 8 px 线宽](docs/images/capture-toolbar.png)

- **框选和长截图**　单击窗口或拖动框选，通过四角和边缘中点调整范围。需要截取长页面时，先点「长截图」，再在选区内滚动。长截图支持 Windows、macOS 和 Linux X11。
- **标注和取色**　绘制箭头、直线、虚线、矩形和椭圆，添加文字、编号、高亮或马赛克。新建标注的基础线宽为 8 px。点击色轮可自定义颜色。放大取色时，按 C 复制 RGB 值，按 Shift + C 复制 HEX 色值。
- **美化和输出**　调整圆角、边距、阴影和背景，复制、另存 PNG 或原位钉图。截图历史支持搜索和星标。上传默认关闭，配置自己的 HTTPS 接口并点击上传后才会发送图片。

## 性能与内存

Transio 使用 iced 和 tiny-skia 在 CPU 上绘制界面。调整选区时，渲染器复用原尺寸截图，合并重叠的重绘区域。编辑大图时，预览按比例缩放到 1700 × 3000 像素以内，导出时使用原图。撤销记录保存标注和选区变化，无需为每一步复制整张截图。

长截图最多拼接 100 帧，画布上限为 256 MiB。此限制仅适用于拼接画布，进程还需要内存存放原图、预览和其他数据。

**Windows 实测**　使用与 [v0.3.0](https://github.com/ventpx/Transio/tree/v0.3.0) 相同源码的本地 Release 构建，在一台 Windows 11 电脑上测试。处理器为 AMD Ryzen AI 7 H 350，内存 32 GB，屏幕分辨率 2880 × 1800，缩放 200%。

| 使用场景 | 工作集 | 专用提交内存 |
| --- | ---: | ---: |
| 托盘待机，窗口关闭 | 31.9 MiB | 20.6 MiB |
| 打开全屏框选界面 | 138.3 MiB | 105.5 MiB |
| 编辑 1370 × 470 像素选区 | 147.8 MiB | 112.9 MiB |
| 取消截图，等待 3 秒后开始采样 | 54.9 MiB | 20.2 MiB |

每个场景每 250 毫秒采样一次，取 20 次的中位数。工作集表示进程当前驻留在物理内存中的页面，专用提交内存表示进程独占的已提交内存。两列不能相加。数值仅统计 Transio 桌面进程，不含外部模型服务。屏幕分辨率、显示器数量、词典和图片大小都会影响占用。

**拖动响应**　横向和对角拖动各测试框选、缩小、放大三种操作。每次持续 2.4 秒，水平方向移动 1050 像素。通过采样选区蓝边的位置，观察到每秒约 60 次更新，相邻更新间隔的中位数为 15–16 毫秒。该指标只反映选区刷新，翻译和 OCR 耗时取决于所选服务、模型和网络。

## 开发与集成

可通过 `transio://query?text=hello` 从其他应用发起查询，或使用[本地 HTTP 接口](server/README.md)进行翻译、语种检测和 OCR。独立服务默认监听 `127.0.0.1:8080`。

安装稳定版 Rust 和[平台构建依赖](docs/development.md)后，在仓库根目录按需运行以下命令。

```sh
# 桌面应用
cargo run --locked -p transio-desktop

# 独立 HTTP 服务
cargo run --locked -p transio-server
```

[贡献指南](CONTRIBUTING.md) · [开发与打包](docs/development.md) · [版本发布](docs/releases.md)

## 项目来源与致谢

- **[Easydict](https://github.com/tisfeng/Easydict)**　感谢 [tisfeng](https://github.com/tisfeng) 和所有贡献者。Transio 的大部分界面设计、交互流程和功能源自 Easydict，部分服务图标、语言资源和实现也来自该项目。参考版本为 [`26769069`](https://github.com/tisfeng/Easydict/tree/26769069d631e93e16e55145f4f6dc96a4149404)。
- **[rust-anything](https://github.com/erkamyaman/rust-anything)**　感谢 [erkamyaman](https://github.com/erkamyaman) 和项目贡献者提供的迁移工具，帮助 Transio 完成初期的 Rust 重构。
- **截图与长截图**　相关实现参考了 [capcap](https://github.com/realskyrin/capcap/tree/f246c2c) 和 ScrollSnap，保留了两者的 MIT 许可声明。

## 许可证

Transio 采用 [GNU GPL v3.0（GPL-3.0-only）](LICENSE)，保留原作者的版权和许可声明。随项目分发的 [iced_tiny_skia 补丁](vendor/iced_tiny_skia/LICENSE)沿用上游 MIT 许可证。第三方商标和服务图标归各自权利人所有。
