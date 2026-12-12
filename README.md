# Transio

![Transio](rust/desktop/assets/Transio-128.png)

Transio 是用 Rust 开发的跨平台桌面翻译和词典应用，支持 macOS、Windows 和 Linux。主窗口、迷你窗口和固定窗口均使用 iced、tiny-skia 和 softbuffer 在 CPU 上绘制。

## 开发

在仓库根目录运行桌面应用。

```sh
cargo run --locked --manifest-path rust/Cargo.toml -p transio-desktop
```

独立 HTTP 服务、平台集成、翻译服务、MDict 词典和桌面程序共用一个 Rust 工作区。构建所需的图标、语言资源和测试样例都在仓库内。

[使用与打包](rust/README.md) · [HTTP 接口](rust/server/README.md) · [GPL-3.0 许可证](LICENSE)

## 来源与授权

本项目保留原作者的版权和许可声明。部分服务图标、翻译资源与实现源自 [tisfeng 的上游项目](https://github.com/tisfeng)，对应源码修订为 `26769069d631e93e16e55145f4f6dc96a4149404`。服务商的商标和图标归各自权利人所有。
