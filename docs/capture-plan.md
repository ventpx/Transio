# Transio 实验截图迁移计划

基线为 Transio 830303e 和 [capcap f246c2c](https://github.com/realskyrin/capcap/tree/f246c2c)。用 rust-anything analyze --lang swift --whole-app 分析后，Capture、Editor、Trigger 依赖 AppKit、回调和共享状态，无法直接生成可调用的桥接单元。按用户操作迁移到 Rust，在原有 iced 多窗口事件循环中执行。

1. **入口与隔离**。实验开关默认关闭，保留原有截图翻译与 OCR。复用设置草稿、全局热键和系统主题。检查旧配置、冲突和中英文。
2. **取图**。参照 FinderSelection、OverlayWindowController 和 HotkeyManager。仅在 Finder 前台读取单个图像。先冻结全部显示器，再为各屏创建遮罩。根据实际帧尺寸换算像素，验证负坐标、反向框选和贴边。
3. **编辑与输出**。参照 Annotations，独立保存底图与可编辑对象，手势结束记一次撤销。预览及输出共用绘制逻辑。提供美化、固定、复制、另存、显式上传和取消，验证源图不变。
4. **长截图**。参照 ScrollFrameMatcher、ScrollStitcher 和 ScrollCapturer，串行采样，检查多个区域的一致位移，区分当前位置与累计长度。测试回滚、静止、固定边缘、歧义、失败恢复及容量限制。
5. **历史与集成**。参照 HistoryRetentionPolicy 和 ClipboardManager。按类型检索、收藏、复制，限制本地缓存。测试真实文件读写以及取消路径，不自动上传或监听系统剪贴板。
6. **验收**。运行格式化、编译和测试。人工检查各系统的录屏权限、混合缩放、Finder、热键、外部录屏可见性和长截图预览位置。记录未验证范围。

## 界面

沿用 theme 的 canvas、paper、ink、muted、link 和高对比度分支，控件圆角 8，分组圆角 14。设置保留顶部导航和分组表单。编辑区以原图为中心，工具按选择、绘制、文本分组，下方只显示相关属性和输出操作。紧凑窗口允许工具栏横向滚动，保留确认和取消。历史按时间倒序，搜索和类型筛选常驻。无需过渡动画。
