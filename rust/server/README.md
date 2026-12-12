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

独立服务默认启用 Google 和有道。有道会并行查询网页翻译和适用的词典。中英查词优先用 V4 接口，日语、韩语和法语与中文互查使用兼容接口。查到翻译和词条时，`translatedText` 返回译文，`dictionaryEntry` 返回详情。两者独立，单个接口不可用时仍显示另一项查询的结果。

可重复传 `--dictionary FILE.mdx` 启用 MDict。与 macOS 原版路由一致，MDict 找到词条后返回的 `translatedText` 为空字符串。桌面应用提供词条内容。

macOS 下可传 `--apple-dictionary` 启用 `AppleDictionary`，传 `--apple-translation` 启用 `Apple`。系统词典默认查找已启用的词典，也可在请求中用 `appleDictionaryNames` 字符串数组指定词典名称。空数组或无匹配时返回 HTTP 400。成功时 `translatedText` 返回词条文本，`HTMLStrings` 为各条目的 HTML。语言识别在 macOS 上对非中日韩长句优先使用 NaturalLanguage，短文本和跨平台回退使用 Rust。

## 流式翻译、查词与句子分析

在本机已运行 Ollama 并安装相应模型的情况下，启动服务并在另一个终端发出请求。

```sh
cargo run --manifest-path rust/Cargo.toml -p easydict-server -- \
  --ollama-url http://127.0.0.1:11434 --model qwen2.5:0.5b
```

```sh
curl -N http://127.0.0.1:8080/streamTranslate \
  -H 'Content-Type: application/json' \
  -d '{"text":"I love reading books in the morning.","sourceLanguage":"en","targetLanguage":"zh-Hans","serviceType":"Ollama","queryType":4}'
```

`queryType` 缺省、0 或 1 表示翻译，2 表示查词，4 表示句子分析。独立服务用目标语撰写解释。内置服务沿用桌面的第一语言偏好，可与目标语不同。

使用 OpenAI 兼容接口时将启动参数改为 `--openai-url URL --model MODEL`，请求使用 `"serviceType":"OpenAI"`。URL 包含完整的聊天接口路径。需要密钥时传 `--key-env VARIABLE`，由该环境变量提供密钥。此组参数与 `--ollama-url` 互斥。桌面内置服务可调用当前会话已启用的流式服务，包括 Claude 和本机命令行客户端。流式响应逐块转发文本，上游结束标识终止响应。

## 原版行为回放

下列命令从仓库根目录运行。10 条录制取自本机中文界面的原版 macOS Debug 应用，包含欢迎语、4 种语言、错误服务、错误模式和缺少字段。Rust Anything 比较状态码、响应头和响应体，仅对 JSON 对象键顺序做规范化。三条服务错误的文本随系统语言改变，重放这套中文录制需要简体中文系统语言。

```sh
cargo build --manifest-path rust/Cargo.toml -p easydict-server
rust-anything app replay rust/server/verification --build "$PWD/rust/target/debug/easydict-server --port {port}"
```

要基于另一个已启用 HTTP 的原版实例录制，设置 `EASYDICT_ORIGINAL_HTTP_PORT` 为该实例实际的环回端口。复制验证目录到临时目录后执行 `rust-anything app record . --http --no-traps --inputs inputs.jsonl --normalize key-order -- python3 forward.py '{port}'`。转发脚本只拷贝 TCP 字节，所有响应均由原版应用生成。

另行验证提示词生成、命令行事件解析和 macOS 词典。前两条命令需要 Swift、Rust Anything 和 Cargo。系统词典测试需要启用包含 `dictionary` 词条的英文词典。最后一条命令访问真实的有道服务。上述测试与 10 条固定 HTTP 回放分开执行。

```sh
python3 rust/services/verification/prompts.py
python3 rust/services/verification/cli.py
cargo test --manifest-path rust/Cargo.toml -p easydict-server --test http named_apple -- --ignored
cargo test --manifest-path rust/Cargo.toml -p easydict-services live_youdao -- --ignored
```

## 图片识别的验证范围

独立和内置 HTTP 服务的 `/ocr` 均在本机处理图片。桌面可单独选择有道、OpenAI 兼容接口或 Ollama，此时会将图片发送给所选服务。未配置有道智云时，原版有道演示接口可能返回 401。配置 App ID 与密钥时需要启用[有道智云图片翻译](https://ai.youdao.com/DOCSIRMA/html/trans/api/tpfy/index.html)。OpenAI 兼容接口及 Ollama 需选用支持图片输入的模型。

以下可选测试上传仓库内生成的英文测试图。有道智云测试读取 `EASYDICT_TEST_YOUDAO_ID` 和 `EASYDICT_TEST_YOUDAO_SECRET`。Ollama 测试读取 `EASYDICT_TEST_OLLAMA_URL` 和 `EASYDICT_TEST_VISION_MODEL`。OpenAI 兼容接口测试读取 `EASYDICT_TEST_VISION_URL`、`EASYDICT_TEST_VISION_MODEL` 和 `EASYDICT_TEST_VISION_KEY`。

```sh
cargo test --manifest-path rust/Cargo.toml -p easydict-services live_cloud_ocr -- --ignored
cargo test --manifest-path rust/Cargo.toml -p easydict-services live_vision_ocr -- --ignored
cargo test --manifest-path rust/Cargo.toml -p easydict-services live_openai_ocr -- --ignored
```

## 请求格式与兼容边界

支持 JSON、URL 编码表单和带 boundary 的 multipart 请求。上传字段以请求体上限约束，文件名不会当作本地路径使用。Rust 会拒绝空 boundary 并返回 415。原版实测会断开连接。非法 JSON 报错中的系统字典键顺序可能不同。流式上游错误经过脱敏，保留服务模型名和响应结构。

原版请求录制和重跑方法见 [迁移复核](../HANDOFF.md)。动态错误的人工关联状态见 [逐项核查](../OBLIGATIONS.md)。
