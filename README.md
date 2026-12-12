# Transio

Easydict 的跨平台 Rust 桌面移植，目标平台为 macOS、Windows 和 Linux。界面使用 iced、tiny-skia 和 softbuffer 在 CPU 上绘制。项目正在迁移中，应用内保留 Easydict 的名称与交互习惯。

## 启动桌面应用

```sh
cargo run --locked --manifest-path rust/Cargo.toml -p easydict-desktop
```

[使用与打包说明](rust/README.md) · [功能验收记录](rust/MAP.md) · [38 项迁移核查](rust/OBLIGATIONS.md) · [本地 HTTP 接口](rust/server/README.md)

## 原版与验证

Rust 工作区来自 Easydict 移植提交 `f50dd985`。原版图标、语言资源与行为对照基于 [tisfeng/Easydict @ 26769069](https://github.com/tisfeng/Easydict/tree/26769069d631e93e16e55145f4f6dc96a4149404)，保留原项目的 [GPL-3.0 许可证](LICENSE)。桌面和服务程序均独立构建。Swift 仅用于录制参考行为。

在 macOS 上执行 Rust Anything 对照脚本前，在新克隆的仓库根目录准备参考源文件。完整应用清单应在包含原版完整工程的迁移工作树上检查。

```sh
git clone --no-checkout https://github.com/tisfeng/Easydict.git reference
git -C reference archive 26769069d631e93e16e55145f4f6dc96a4149404 Easydict/Swift Easydict/objc | tar xf -
```
