# Easydict 本地 HTTP 服务

在仓库根目录运行以下命令启动服务。默认监听 `127.0.0.1:8080`，按 Ctrl-C 关闭。

```sh
cargo run --manifest-path rust/Cargo.toml -p easydict-server -- --port 8080
```

```sh
curl -sS http://127.0.0.1:8080/detect \
  -H 'Content-Type: application/json' -d '{"text":"词典使用说明"}'
curl -sS http://127.0.0.1:8080/translate \
  -H 'Content-Type: application/json' \
  -d '{"text":"dictionary","sourceLanguage":"en","targetLanguage":"zh-Hans","serviceType":"Youdao"}'
```

| 路由 | 请求与结果 |
| --- | --- |
| `GET /` | 返回原应用的欢迎语 |
| `POST /detect` | 接收 `text`，返回 `sourceLanguage` |
| `POST /translate` | 接收 `text`、`targetLanguage`、`serviceType` 和可选的 `sourceLanguage`、`queryType`，返回 `translatedText`、`sourceLanguage`，有道查词时还可返回 `dictionaryEntry` 中的音标、释义、词形和标签 |
| `POST /streamTranslate` | 使用同样的请求字段，通过 SSE 逐块发送 OpenAI 兼容的 chat completion JSON |
| `POST /ocr` | 接收 Base64 编码的 `imageData` 和可选的 `sourceLanguage`，返回 `ocrText`、`sourceLanguage`。JSON 请求体上限 10 MiB |
| `GET /selectedText` | 从当前系统选区读取文本并返回 `selectedText`，需要相应系统权限 |

独立服务使用 Google 和有道。可重复传 `--dictionary FILE.mdx` 启用 MDict。与 macOS 原版路由一致，MDict 找到词条后返回的 `translatedText` 为空字符串。桌面应用提供词条内容。

要测试真实流式模型，可在显式启动时传 `--openai-url http://127.0.0.1:11434/v1/chat/completions --model MODEL`，调用 `/streamTranslate` 并指定 `serviceType: "OpenAI"`。服务需要密钥时传 `--key-env VARIABLE`，由该环境变量提供密钥。桌面应用启用内置服务时使用当前会话已启用的翻译服务。

语言识别使用 Rust 实现，结果可能与 macOS NaturalLanguage 有差异。指定名称的系统词典和句子分析模式仍待移植。流式传输按分块到达顺序转发，上游结束标识终止响应。自动化 HTTP 测试使用真实环回监听器和 MDX 文件。

## 原版行为回放

下列命令从仓库根目录运行。10 条录制取自本机中文界面的原版 macOS Debug 应用，包含欢迎语、4 种语言、错误服务、错误模式和缺少字段。Rust Anything 比较状态码、响应头和响应体，仅对 JSON 对象键顺序做规范化。三条服务错误的文本随系统语言改变，重放这套中文录制需要简体中文系统语言。

```sh
cargo build --manifest-path rust/Cargo.toml -p easydict-server
rust-anything app replay rust/server/verification --build "$PWD/rust/target/debug/easydict-server --port {port}"
```

要基于另一个已启用 HTTP 的原版实例录制，设置 `EASYDICT_ORIGINAL_HTTP_PORT` 为该实例实际的环回端口。复制验证目录到临时目录后执行 `rust-anything app record . --http --no-traps --inputs inputs.jsonl --normalize key-order -- python3 forward.py '{port}'`。转发脚本只拷贝 TCP 字节，所有响应均由原版应用生成。

在本机另行实测时，原版默认有道查询 `dictionary` 得到翻译“字典”，Rust 的 `Youdao` 词典服务返回详细词条。这项行为仍有差异，未计入上述 10 条回放。
