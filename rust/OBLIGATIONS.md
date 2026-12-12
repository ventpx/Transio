# 2026-12-12 · 38 项迁移核查记录

在含原版源码的工作树运行 Rust Anything 5.3.1。初始 38 项由 27 个导出、5 条错误路径和 6 类扫描范围组成。复查还有 **2 项待确认**，没有豁免。此清单用于跟踪原始 38 项，不能代表整个桌面应用的完成度。

## 27 个导出

每行都执行了原版录制、Rust 构建、差异比较和 gate。15 组共 945 条。根扫描自动匹配原版的 20 个顶层导出。工具在识别到根 `rust/app-cases` 后会从原版扫描排除整个移植目录，因此后 7 个验证函数以逐项 gate 单列。未将它们计作根扫描自动匹配。

| 序号 | 源文件与导出 | 录制 | 复核方式 |
| --- | --- | --- | --- |
| 1 | `ServiceConfigurationKey.swift#serivceConfigurationKey` | [272 条](ra-keys-service/cases.jsonl) | 自动匹配 |
| 2 | `WindowConfigurationKey.swift#windowConfigurationKey` | [8 条](ra-keys-window/cases.jsonl) | 自动匹配 |
| 3 | `configure.swift#configure` | [4 条](ra-http-configure/cases.jsonl) | 自动匹配 |
| 4 | `routes.swift#routes` | [4 条](ra-http-routes/cases.jsonl) | 自动匹配 |
| 5 | `ClaudeCodeParser.swift#parseClaudeCodeError` | [198 条](ra-service-claude/cases.jsonl) | 自动匹配 |
| 6 | `MDictManager.swift#dictionariesForLookup` | [5 条](ra-mdict-manager/cases.jsonl) | 自动匹配 |
| 7 | `MDictManager.swift#importDictionary` | [11 条](ra-mdict-manager/cases.jsonl) | 自动匹配 |
| 8 | `MDictManager.swift#moveDictionary` | [12 条](ra-mdict-manager/cases.jsonl) | 自动匹配 |
| 9 | `MDictManager.swift#removeDictionary` | [3 条](ra-mdict-manager/cases.jsonl) | 自动匹配 |
| 10 | `MDictManager.swift#setEnabled` | [6 条](ra-mdict-manager/cases.jsonl) | 自动匹配 |
| 11 | `MDictRIPEMD128.swift#ripemd128` | [12 条](ra-mdict-digest/cases.jsonl) | 自动匹配 |
| 12 | `ChatMessage.swift#chatMessagePair` | [9 条](ra-service-chat/cases.jsonl) | 自动匹配 |
| 13 | `ChatMessage.swift#systemMessage` | [3 条](ra-service-chat/cases.jsonl) | 自动匹配 |
| 14 | `VolcanoSigning.swift#volcanoSigning` | [48 条](ra-service-volcano/cases.jsonl) | 自动匹配 |
| 15 | `AppleScriptTask.swift#appleScript` | [24 条](ra-script/cases.jsonl) | 自动匹配 |
| 16 | `MMLog.swift#MMAssert` | [24 条](ra-log/cases.jsonl) | 自动匹配 |
| 17 | `MMLog.swift#log` | [12 条](ra-log/cases.jsonl) | 自动匹配 |
| 18 | `MMLog.swift#logError` | [12 条](ra-log/cases.jsonl) | 自动匹配 |
| 19 | `MMLog.swift#logInfo` | [12 条](ra-log/cases.jsonl) | 自动匹配 |
| 20 | `MMLog.swift#logWarn` | [12 条](ra-log/cases.jsonl) | 自动匹配 |
| 21 | `Adapter.swift#digestBytes` | [12 条](ra-mdict-adapter/cases.jsonl) | 验证适配器 |
| 22 | `Adapter.swift#inflectedForms` | [8 条](ra-mdict-adapter/cases.jsonl) | 验证适配器 |
| 23 | `Adapter.swift#lookupResourceSample` | [4 条](ra-mdict-adapter/cases.jsonl) | 验证适配器 |
| 24 | `Adapter.swift#lookupSample` | [11 条](ra-mdict-adapter/cases.jsonl) | 验证适配器 |
| 25 | `Support.swift#logError` | [5 条](ra-mdict-log/cases.jsonl) | 验证适配器 |
| 26 | `normalize.swift#clean` | [70 条](ra-clean/cases.jsonl) | 验证适配器 |
| 27 | `viewport.swift#viewport` | [144 条](ra-viewport/cases.jsonl) | 验证适配器 |

配置、日志和脚本桥接只替换外部存储、日志接收端或系统调用边界。测试不向用户配置写入内容。签名测试固定时间，实际请求按发送时刻签名。Vapor 注册表对照检查路由注册，HTTP 行为另行回放。Swift 桥目前没有自动的留出样本模糊测试。

## 5 条错误路径

按原清单相同源码分支的顺序列出。四条 HTTP 请求均在原版和 Rust 返回 400，完整请求和响应保存在链接中。动态消息和枚举错误需要人工关联。前两项按用户选择保留待确认，未写入绑定。

| 序号 | 原版位置与输入 | 复现实例 | 清单状态 |
| --- | --- | --- | --- |
| 28 | routes.swift 第 24 行，/translate 不支持 MissingService | [`http:bad-service`](app-cases/http/bad-service.toml) · [响应](app-cases/http/bad-service.body) | 待确认 |
| 29 | routes.swift 第 40 行，/translate 拒绝流式 Ollama | [`http:translate-stream`](app-cases/http/translate-stream.toml) · [响应](app-cases/http/translate-stream.body) | 待确认 |
| 30 | routes.swift 第 78 行，/streamTranslate 拒绝非流式 Youdao | [`http:stream-of-nonstream`](app-cases/http/stream-of-nonstream.toml) · [响应](app-cases/http/stream-of-nonstream.body) | 已按用户确认绑定 |
| 31 | routes.swift 第 70 行，/streamTranslate 不支持 MissingService | [`http:stream-bad-service`](app-cases/http/stream-bad-service.toml) · [响应](app-cases/http/stream-bad-service.body) | 已按用户确认绑定 |
| 32 | MDictManager.swift，导入 bad.txt，MDictError.invalidFormat | [`unit:rust/ra-mdict-manager:6`](ra-mdict-manager/cases.jsonl#L6) | 已按用户确认绑定 |

## 6 类人工核查

| 序号 | 范围 | 决策 | 依据和限制 |
| --- | --- | --- | --- |
| 33 | `export` | ADR-010 | 工具列出 27 个导出，另用原版源码、菜单、窗口及系统入口清单补充检查。Swift 扫描不覆盖全部 Objective-C 和类方法，无法证明所有行为一致。 |
| 34 | `command` | ADR-006 | 原版是 GUI，源码未发现公开 CLI 子命令，外部翻译 CLI 属于被调用的服务。 |
| 35 | `flag` | ADR-007 | 原版应用未解析自定义命令行参数。新版独立 server 的参数与 --ocr-preview 是新增入口。 |
| 36 | `route` | ADR-008 | 已逐行核对 Vapor 的 GET /、GET /selectedText 及 POST /detect、/ocr、/translate、/streamTranslate。easydict:// 深链单列为桌面入口。 |
| 37 | `env` | ADR-009 | 原版直接读取集中于 SHELL、PATH 和 Claude、Codex、Copilot、Antigravity 的模型、认证、代理与证书环境。确认只记录变量范围，不表示账户已实测。 |
| 38 | `error-path` | ADR-011 | 工具只列出 Vapor 的 4 条错误和 MDict 导入的 1 条错误，另用 Rust 测试覆盖输入、权限、上游失败等。不能据此证明所有错误路径已覆盖。 |

具体记录见 [用户确认范围](obligations-decisions.toml)、[人工关联](obligations-bindings.toml) 和 [决策记录](DECISIONS.md)。检查 `AppDelegate+EZURLScheme.m` 的 query 和简写入口、桌面菜单与快捷键、各服务的 CLI 环境白名单及 Vapor 注册表。GUI 交互、凭据和操作系统权限需另外实测，见 [功能清单](MAP.md)。

## 重跑

请在原版完整工程中按 [复核入口](HANDOFF.md) 准备参考文件。`rust-anything obligations . --evidence --json` 展示各个自动匹配和人工关联。`rust-anything obligations . --check --json` 仍应对上面的两项返回非零状态。单独克隆 Transio 缺少完整原版，直接在其中运行扫描不能证明已清零。
