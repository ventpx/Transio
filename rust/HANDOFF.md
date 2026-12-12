# 复核入口

当前参考与目标见 [MAP.md](MAP.md)、[DECISIONS.md](DECISIONS.md)。首次构建、桌面启动、系统集成依赖和复核命令见 [README.md](README.md)。

1. 运行 Rust 工作区的测试，macOS 上重跑 MDict 录制、diff 和 gate。记录实际边界、匹配数与失败项。
2. 在相应系统测试真实窗口操作。网络单测、交叉编译和宿主机上的模型结果分别记录。
3. 先处理 [MAP.md](MAP.md) 中尚未验收的真实用户路径，再考虑切换现有安装与用户数据。
