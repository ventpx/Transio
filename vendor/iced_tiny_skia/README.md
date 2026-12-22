# Transio CPU 渲染补丁

此目录基于 crates.io 的 `iced_tiny_skia 0.14.1`，对应 iced 仓库提交
`0ecf60664df7b8ac7d7aef5f7279d5323027f693` 的 `tiny_skia` 目录。
原始 crate 的 SHA-256 为 `c267596d742714b1853cc10c3983a367762816fc4836bd3b79f76ce76787d6f8`。
上游 MIT 许可见 LICENSE。工作区使用 Cargo 的本地补丁，应用无需修改系统字体设置。

- `src/lib.rs` 引入 `coverage.rs`。对不超过 18 个物理像素的单色字形，在两个方向各采样两次，保留亚像素偏移和基线，再按覆盖率合并。彩色字形、像素字体和大字号沿用原路径。
- `src/text.rs` 复用 Swash 光栅化上下文，缓存最终字形，包括空白字形。额外采样只发生在缓存未命中时。
- `src/raster.rs` 为无旋转、线性过滤的小图标增加像素对齐和 Lanczos3 缩小缓存。仅处理不超过 32 逻辑像素、96 物理像素且源图不超过 1024 像素的图像。预乘透明度后再缩小可避免透明边缘出现色边。Cargo.toml 的 image 特性复用项目的 image 依赖。
- `src/engine.rs` 和 `src/layer.rs` 将阴影偏移与模糊范围计入重绘区域。局部更新只绘制裁剪范围内的阴影，避免菜单悬停时重复叠色、关闭后残留阴影。
- 图片绘制同时遵守控件和图层的裁剪范围。`src/raster.rs` 缓存解码错误，重复测量损坏图片时返回相同错误。
- `src/layer.rs` 逐项比较画布内容。拖动选区时，同色遮罩只重绘变化的部分。清屏、裁剪与提交画面使用相同的物理像素边界。`src/engine.rs` 按需生成裁剪遮罩，同一批绘制可复用相同裁剪范围。
- `src/raster.rs` 从共享的原尺寸不透明 RGBA 图像直接读取变化区域，省去整屏 BGRA 副本。缩放预览按裁剪范围采样。`src/window/compositor.rs` 在 Windows 上局部提交画面，重绘区域总面积达到整屏时合并绘制。

在仓库根目录运行 `cargo test --locked -p iced_tiny_skia --lib`。升级 iced 时对照新版本移植上述变更，用 `cargo tree -i iced_tiny_skia` 检查实际依赖路径，再检查普通和高分屏的中英文混排、图标、深色外观及缩放。上游提供等价功能后可移除本地补丁和打包脚本中对应的许可复制步骤。
