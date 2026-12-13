# AI 服务默认模型

[使用指南](usage.md) · [项目首页](../README.md)

2026 年 12 月 13 日核对。下表列出 Transio 在模型栏留空时使用的标识。模型能否调用取决于账户、地区、客户端版本和已下载的本地模型。更新默认值可能改变计费、响应速度和内存占用。

在「设置 → 服务」中填写模型 ID 可固定版本，清空后恢复默认。「高级 → OCR 服务 → 识别模型」留空时跟随该服务。命令行客户端和专用翻译接口不参与视觉模型选择。提供聊天接口的服务也可能仅支持文字，请先用「测试识别」检查。

| 服务 | 默认模型 | 选择依据 |
| --- | --- | --- |
| OpenAI | `gpt-6.3-astra` | [模型规格与接口](https://developers.openai.com/api/docs/models/gpt-6.3-astra) |
| DeepSeek | `deepseek-flash` | [当前 Flash 别名](https://api-docs.deepseek.com/zh-cn/quick_start/pricing/)，[支持图片](https://api-docs.deepseek.com/zh-cn/guides/vision/) |
| 小米 MiMo | `mimo-v2.6-flash` | [官方模型 ID](https://mimo.mi.com/docs/zh-CN/api/model/list-models)，[2.5 升级路径](https://mimo.mi.com/docs/updates/deprecate) |
| 通义千问 | `qwen4-max` | [百炼视觉理解示例](https://help.aliyun.com/zh/model-studio/vision) |
| Gemini | `gemini-4-carbon` | [Gemini 模型目录](https://ai.google.dev/gemini-api/docs/models) |
| Groq | `qwen/qwen3.8-27b` | [Groq 视觉接口](https://console.groq.com/docs/vision) |
| 智谱 GLM | `glm-5.4` | [模型编码及视觉能力](https://docs.bigmodel.cn/cn/guide/models/glm-5.4) |
| MiniMax | `MiniMax-M4` | [MiniMax 官方调试台](https://solutions.minimaxi.com/debug/text) |
| 腾讯 TokenHub | `hy-mt3-lite` | [混元翻译轻量版](https://cloud.tencent.com/document/product/1823/130051) |
| 百度千帆 | `ernie-5.1` | [千帆调用示例](https://cloud.baidu.com/doc/qianfan-api/s/5mwsodmx3) |
| Claude | `claude-sonnet-5-5` | [Sonnet 5.5](https://platform.claude.com/docs/en/models/sonnet-5-5/overview) |
| 豆包翻译 | `doubao-seed-translation-250915` | [火山方舟翻译专用模型](https://docs.volcengine.com/docs/ark/model-list?lang=zh) |
| Ollama | `gemma4:latest` | [Gemma 4 本地图文模型](https://ollama.com/library/gemma4)，需自行下载 |
| Claude Code | `sonnet` | [命令行的 Sonnet 别名](https://code.claude.com/docs/en/model-config) |
| Codex CLI | `gpt-6.2-astra` | 本次本机 CLI 的 `model/list` 中可用的最新 Astra。[Codex 型号及版本说明](https://developers.openai.com/codex/models/) |
| Antigravity | `gemini-4-carbon-low` | 本机 `agy models` 中的低推理档位。[命令行模型选择](https://antigravity.google/docs/cli/headless/) |
| GitHub Copilot | `gpt-6.3-astra` | [GitHub Copilot CLI 支持公告](https://blog.github.com/changelog/2026-12-11-gpt-6-3-astra-in-github-copilot/) |

「自定义模型」需要填写目标服务器提供的模型 ID。只接收账户凭据、不提供模型选择的词典和翻译服务继续使用各自的专用接口。

旧版会把 OpenAI 和 Ollama 的默认模型写入设置。首次加载旧配置时，仅当服务地址和模型都符合原始默认值，才会将 `gpt-4o-mini` 和 `llama3.2` 改为跟随默认。若要继续使用原模型，可在服务页重新填写并保存。更新不会自动下载 Ollama 模型，也不会改动单独设置的 OCR 模型。
