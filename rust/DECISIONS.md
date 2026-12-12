# Rust 桌面版迁移决定

## ADR-001  三端独立应用
用户要求 Linux、Windows 和 macOS 全部支持，桌面查询、设置、划词、OCR、词典、翻译、语音及集成功能均在范围内。Swift 和 Objective-C 工程作为参考实现，在 Rust 新程序旁边保留。按用户确认，Windows/Linux 使用等价的本地词典和离线翻译引擎，结果须标明实际引擎或词典名称。

## ADR-002  CPU 绘制
查询窗口采用 iced、tiny-skia 和 softbuffer。Cargo 配置关闭 iced 默认特性，显式选择软件后端。文本输入需支持 IME 和复杂文字整形。验收需包括源应用的窗口、主题、输入法、多个服务的结果、快捷键、不同缩放比例及各操作系统窗口交互。

## ADR-003  行为对照
Rust Anything 的 Swift 分析覆盖顶层函数。原应用同时使用 Objective-C、SwiftUI、AppKit、Vapor 及第三方与系统服务。对能复现的核心使用原代码录制和精确重放。桌面交互须在相应系统按真实用户路径验证；实时网络服务须记录请求成功、限流、无凭据等不同结果。纯 Rust 可执行程序本身是新入口。工具的 CLI/HTTP front door 无法验收 GUI。

## ADR-004  发布边界
开发构建使用独立的应用标识和数据目录以便与原 macOS 应用并行验收。仓库中的原实现仍可构建。发布签名、凭据、现有用户数据迁移和原 App 切换需单独验收。

## ADR-005  导入与选区写入
原版偏好仅按已识别的键导入，保存草稿时合并记录，保留原版安装及数据。导入不得更换凭据或接收数据的地址。macOS 的两种替换动作均需指定模型并分配快捷键。模型响应结束后再次核对原控件、可写性、选区和原文，再通过辅助功能写入。选区改变、只读、空响应或超时时保留原文。

## ADR-006: Attest 1 family: command
Status: accepted (2026-12-12)
Context: the ledger cannot prove this family complete (`command`: unknown, 0 listed, 8 not listed)
Decision: attested by a person, because 原版是 GUI，源码未发现公开 CLI 子命令，外部翻译 CLI 属于被调用的服务。
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed

## ADR-007: Attest 1 family: flag
Status: accepted (2026-12-12)
Context: the ledger cannot prove this family complete (`flag`: unknown, 0 listed, 8 not listed)
Decision: attested by a person, because 原版应用未解析自定义命令行参数。新版独立 server 的参数与 --ocr-preview 是新增入口。
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed

## ADR-008: Attest 1 family: route
Status: accepted (2026-12-12)
Context: the ledger cannot prove this family complete (`route`: unknown, 0 listed, 8 not listed)
Decision: attested by a person, because 已逐行核对 Vapor 的 GET /、GET /selectedText 及 POST /detect、/ocr、/translate、/streamTranslate。easydict:// 深链单列为桌面入口。
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed

## ADR-009: Attest 1 family: env
Status: accepted (2026-12-12)
Context: the ledger cannot prove this family complete (`env`: unknown, 0 listed, 8 not listed)
Decision: attested by a person, because 原版直接读取集中于 SHELL、PATH 和 Claude、Codex、Copilot、Antigravity 的模型、认证、代理与证书环境。确认只记录变量范围，不表示账户已实测。
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed

## ADR-010: Attest 1 family: export
Status: accepted (2026-12-12)
Context: the ledger cannot prove this family complete (`export`: partial, 20 listed, 8 not listed)
Decision: attested by a person, because 工具列出 27 个导出，另用原版源码、菜单、窗口及系统入口清单补充检查。Swift 扫描不覆盖全部 Objective-C 和类方法，无法证明所有行为一致。
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed

## ADR-011: Attest 1 family: error-path
Status: accepted (2026-12-12)
Context: the ledger cannot prove this family complete (`error-path`: partial, 5 listed, 8 not listed)
Decision: attested by a person, because 工具只列出 Vapor 的 4 条错误和 MDict 导入的 1 条错误，另用 Rust 测试覆盖输入、权限、上游失败等。不能据此证明所有错误路径已覆盖。
Consequences: `app lift` accepts the family as it is listed today; the attestation stops holding as soon as the ledger of the family changes, and a new one is then needed
