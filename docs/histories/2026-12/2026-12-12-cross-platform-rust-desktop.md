# 2026-12-12 | 任务：移植跨平台 Rust 桌面程序

- 状态：in-progress
- **Links:** None
- **Context:** Codex / GPT-6 / macOS 27.2.1 / Xcode 27.2

### 目标

以现有 macOS 应用为行为与界面对照，交付 CPU 绘制的 macOS、Linux 和 Windows Rust 桌面应用。

### 关键决策与变更

- 独立 Cargo 工作区共享查询服务、本地词典、系统集成及桌面界面。Apple 专属服务的跨平台等价引擎须明确标名。
- 系统屏幕录制、剪贴板选区、文件及语音操作通过用户所在平台执行。
- UI 由 iced 的软件后端绘制，保留原工程用于测试和行为录制。

### 验证

[工作区说明](../../../rust/README.md) 记录可复核运行命令，[迁移表](../../../rust/MAP.md) 按真实用户路径区分实现与验收。

- 原版 Xcode build-for-testing 成功，项目自身零警告。Rust 工作区测试、格式与 macOS、Linux、Windows 目标严格 Clippy 通过。
- macOS ARM64 与 Ubuntu ARM64 X11 使用桌面入口实测。Windows x64 和 Linux x64 完成交叉构建。
- Rust Anything 回放了原版 MDict、OCR 文本清理、窗口增长、Anki 模板、语言映射和 HTTP 样本。整应用核对清单仍有开放项。

### 后续

继续验收原版窗口和平台集成、服务凭证、发布包与数据兼容。
