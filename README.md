<p align="center">
  <img src="desktop/assets/Transio-128.png" width="96" height="96" alt="Transio">
</p>

# Transio

**简体中文** · [English](README.en.md)

**划词翻译、截图识字与标注，随时在当前屏幕上使用。**

Transio 是一款用 Rust 编写的桌面翻译与截图工具，支持 Windows、macOS 和 Linux。读外文文档时，选中一句话就能对照多家译文和本地词典。遇到视频字幕、扫描件或报错弹窗，框选屏幕就能提取文字、查看译文，或直接在原图上标注。

[下载最新版](https://github.com/ventpx/Transio/releases/latest) · [使用指南](docs/usage.md) · [性能与内存](#性能与内存) · [HTTP 接口](server/README.md) · [反馈问题](https://github.com/ventpx/Transio/issues/new/choose)

![截图工具栏。选中箭头工具后可切换线型、颜色和线宽，默认线宽为 5 px](docs/images/capture-toolbar.png)

## 选中文字，或框选屏幕

| 想做什么 | 操作 |
| --- | --- |
| 阅读网页时查一个词 | 在支持的应用中选中文字，点击旁边的翻译图标。可指定打开主窗口、迷你窗口或固定窗口。 |
| 复制截图里的报错信息 | 框选弹窗，点击「提取文字」，在浮层中拖选错误码并复制。 |
| 只翻译一行字幕 | 框选字幕，点击「翻译选区」。有多行时，可在「原文」里点选高亮行再翻译。 |
| 把问题标给同事看 | 按 Esc 收起文字浮层，继续画箭头、加编号或打马赛克，再复制图片。识别高亮和译文不会写进导出的图片。 |

## 下载与安装

[v0.5.1 正式版](https://github.com/ventpx/Transio/releases/tag/v0.5.1) 的安装包均包含桌面应用和独立的 HTTP 服务。手动升级前请保存当前内容。Windows 安装向导可在应用运行时提示你退出或选择「结束并继续安装」。

| 平台 | 安装包 | 安装方式 |
| --- | --- | --- |
| Windows x64 | [EXE](https://github.com/ventpx/Transio/releases/download/v0.5.1/Transio-v0.5.1-windows-x86_64.exe) | 运行安装向导，按需更改安装位置。升级默认沿用原目录 |
| macOS 13+ · Apple Silicon | [DMG](https://github.com/ventpx/Transio/releases/download/v0.5.1/Transio-v0.5.1-macos-arm64.dmg) | 将 Transio 拖到「应用程序」，启动后从菜单栏打开 |
| Ubuntu / Debian amd64 · glibc 2.39+ | [DEB](https://github.com/ventpx/Transio/releases/download/v0.5.1/Transio-v0.5.1-linux-x86_64.deb) | 双击安装，或在下载目录执行 `sudo apt install ./Transio-v0.5.1-linux-x86_64.deb` |

Windows 安装包未签名，macOS 应用采用临时签名、未经 Apple 公证。下载 [SHA256SUMS](https://github.com/ventpx/Transio/releases/download/v0.5.1/SHA256SUMS) 后，可按[发布指南](docs/releases.md)校验安装包。

**自动更新**　使用 v0.4.0 或更早版本时，需要先手动安装一次 v0.5.1。此后，Transio 默认在后台下载并校验正式版，正常退出时安装。也可在「设置 → 关于」查看进度、点击「立即更新并重启」或关闭[自动更新](docs/usage.md#自动更新)。Linux 安装时需要系统授权。

## 第一次使用

1. **配置翻译服务**　在「设置 → 服务」中选择窗口，启用需要的服务并调整顺序。输入文字后按 **Enter** 查询，按 **Shift + Enter** 换行。
2. **开启划词图标**　在「设置 → 通用 → 划词翻译」打开「选中文字时显示翻译图标」并保存。Windows、macOS 和 Linux X11 支持此功能。仅选中文字不会发起查询，可在「禁止名单」中排除应用。
3. **开启截图与标注**　在「设置 → 截图」启用并保存。Windows 和 Linux 默认按 **F1**，macOS 默认连按两次 **⌘**。升级会保留原快捷键，可在此页重置。

> **Google 翻译升级提示**　从 v0.4.0 起，Google 翻译和可选的 Google 语种识别需要自己的 API 密钥。请在 Google Cloud 项目中启用 Cloud Translation API（Basic v2），然后在「设置 → 服务 → Google 翻译」填写密钥并保存。调用可能产生费用。未配置密钥时，Transio 不会请求 Google 翻译接口。[查看服务设置](docs/usage.md#词典与翻译服务)

### 默认快捷键

| 操作 | Windows / Linux 默认快捷键 | macOS 默认快捷键 |
| --- | --- | --- |
| 打开输入窗口 | Alt + A | ⌥A |
| 翻译选中文字 | Alt + D | ⌥D |
| 截图翻译 | Alt + S | ⌥S |
| 截图识字并复制 | Alt + Shift + S | ⌥⇧S |
| 截图与标注（需启用） | F1 | 连按两次 ⌘ |

「截图与标注」框选时不会自动识字或翻译。要直接获取译文，请按 **Alt + S**，macOS 用 **⌥S**。Windows 划词图标依赖应用提供选区，密码框和受权限限制的窗口可能不会显示图标。

macOS 划词和截图需要相应的辅助功能和屏幕录制权限。Wayland 的全局快捷键由桌面门户管理。详见[系统集成](docs/usage.md#系统集成)。

## 翻译、查词与复习

- **对照译文**　为主窗口、迷你窗口和固定窗口分别设置服务与排序。例如，划词时用迷你窗口查词，读长句时在主窗口对照有道和 Google 的翻译。
- **离线词典**　支持 MDX 词典、配套的 MDD 插图和词条链接。macOS 还可查询系统词典。
- **图片识字**　从截图、图片文件或剪贴板读取文字。[OCR 预览](docs/usage.md#ocr-预览)在本机识别，可对照原图检查分区、复制文字或将选段送去翻译。
- **模型辅助阅读**　接入本地 Ollama 或 OpenAI 兼容服务，使用流式翻译、句子分析和润色。可按服务[选择模型](docs/models.md)。
- **生词复习**　管理历史和收藏，将查询结果保存到本地生词本，或通过 AnkiConnect 添加到 Anki。

**离线使用**　启用在线翻译时，原文会发送给所选服务。若选择云端 OCR，图片也会发送给对应服务。需要离线处理时，请关闭在线服务，使用本地词典，并将语种识别和 OCR 设为本机处理。使用 Ollama 前需先下载模型。

## 截图与标注

从托盘或菜单栏选择「截图与标注」，单击窗口或拖动框选。选区工具栏里有两种文字操作。

- **提取文字**　在本机识别选区原图，单击高亮行查看该行，点「显示全文」恢复。可复制全文，也可在浮层中拖选一部分后按 **Ctrl + C** 或 **⌘C**。
- **翻译选区**　沿用翻译窗口的目标语言，使用主窗口中第一个可用的翻译服务。可以在「原文」和「翻译」之间切换并复制结果。按 **Esc** 返回标注。

识字使用原始像素。即使在选区上画了马赛克，被遮住的文字仍可能被识别。使用在线翻译前请先核对原文，或将敏感区域排除在选区之外。

### 编辑与导出

- **框选和长截图**　单击窗口或拖动框选，通过四角和边缘中点调整范围。需要截取长页面时，先点「长截图」，再在选区内滚动。长截图支持 Windows、macOS 和 Linux X11。
- **标注和取色**　绘制箭头、直线、虚线、矩形和椭圆，添加文字、编号、高亮或马赛克。新建标注的基础线宽为 5 px，点击线宽数值可恢复默认值。点击色轮可自定义颜色。放大取色时，按 C 复制 RGB 值，按 Shift + C 复制 HEX 色值。
- **美化和输出**　调整圆角、边距、阴影和背景，复制、另存 PNG 或原位钉图。截图历史支持搜索和星标。上传默认关闭，配置自己的 HTTPS 接口并点击上传后才会发送图片。

## 性能与内存

Transio 使用 iced 和 tiny-skia 在 CPU 上绘制界面。截图编辑器按需缩放大图预览，按原图分辨率导出。撤销时只记录标注和选区变化。Windows 隐藏翻译窗口后会释放绘图缓冲，同时保留输入和译文。

**Windows 实测**　在一台 2880 × 1800 单屏电脑上，使用本次发布前的本地 Release 测试构建，从托盘启动后连续划词 45 次，再连续截图、标注并导出 12 次。

| 同一进程的不同阶段 | 总工作集 | 私有工作集 |
| --- | ---: | ---: |
| 启动到托盘，尚未打开主窗口 | 24.0 MiB | 4.2 MiB |
| 连续划词后隐藏翻译窗口 | 48.3 MiB | 9.3 MiB |
| 最后一次截图关闭约 3 秒后 | 69.7 MiB | 9.9 MiB |
| 继续静置至约 30 秒 | 49.9 MiB | 9.9 MiB |

总工作集包含共享页面，私有工作集是其中由应用独占的部分。这轮测试的总工作集峰值为 144.7 MiB。测试使用本地模拟翻译服务，原生抓屏后用固定图案代替屏幕内容，选区为 2160 × 1170 像素，导出到 PNG 就绪为止。数据仅统计桌面进程，不含系统剪贴板写入、OCR 和外部模型，实际占用随设备、选区与内容而变。

长截图最多拼接 100 帧，拼接画布上限为 256 MiB。原图、预览和其他数据另占内存。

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
