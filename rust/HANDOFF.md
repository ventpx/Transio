# 复核入口

当前参考与目标见 [MAP.md](MAP.md)、[DECISIONS.md](DECISIONS.md)。首次构建、桌面启动、系统集成依赖和复核命令见 [README.md](README.md)。

1. 运行 Rust 工作区的测试，macOS 上重跑 MDict 录制、diff 和 gate。记录实际边界、匹配数与失败项。
2. 在相应系统测试真实窗口操作。网络单测、交叉编译和宿主机上的模型结果分别记录。
3. 先处理 [MAP.md](MAP.md) 中尚未验收的真实用户路径，再考虑切换现有安装与用户数据。

## 在独立目录还原原版清单

从 Transio 根目录运行。每次创建新目录，保留原始应用和现用配置。下列命令只读取原版代码和提交中的 Rust 目录。

```sh
ref=$(mktemp -d)
git clone --no-checkout https://github.com/tisfeng/Easydict.git "$ref/Easydict"
git -C "$ref/Easydict" checkout --detach 26769069d631e93e16e55145f4f6dc96a4149404
git archive HEAD rust | tar xf - -C "$ref/Easydict"
cd "$ref/Easydict"
rust-anything obligations . --evidence --json
rust-anything obligations . --check
```

最后一条命令会保留两条待确认项。请勿自动写入绑定、豁免或完成声明。运行 [README](README.md) 中的原生录制脚本可重新生成临时桥接单元并比较留存文件。各 `ra-*` 目录只保存原工具生成的清单和样例，编译所用代码取自生产模块与验证脚本。

## 本机 HTTP 回放

在简体中文 macOS 上构建 Rust 服务，使用独立目录中原版的 Debug 构建产物重建 Vapor 参考进程。原版构建须启用测试并具备原项目所需的 Xcode、依赖和工作区。把 `DERIVED_DATA` 设置为此次构建使用的 DerivedData 目录。

```sh
cargo build --locked --manifest-path rust/Cargo.toml -p easydict-server
rust-anything app replay . --build "$PWD/rust/target/debug/easydict-server --port {port} --ollama-url http://127.0.0.1:1 --model local"
python3 rust/server/verification/vapor.py "$DERIVED_DATA/Build/Products/Debug"
```

回放中的 Ollama 地址只用于注册流式服务，错误应在发起上游请求前返回。Vapor 脚本以临时偏好和环回地址启动原版，核对路由注册、请求解码和响应。两次录制中 JSON 对象的键顺序可能不同。错误中的用户输入不得写入运行日志。
