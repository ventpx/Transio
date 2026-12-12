//! Connection profiles from the source application's service catalog.

use crate::Provider;

#[derive(Clone, Copy)]
pub struct ServiceProfile {
    pub id: &'static str,
    pub name: &'static str,
    pub default_model: Option<&'static str>,
    pub account_label: Option<&'static str>,
    pub needs_key: bool,
    pub(crate) api: Api,
}

#[derive(Clone, Copy)]
pub(crate) enum Api {
    Chat(&'static str),
    Claude,
    Cli(crate::cli::Backend),
    Baidu,
    NiuTrans,
    Caiyun,
    Doubao,
    Alibaba,
    Volcano,
    Microsoft,
    YoudaoCloud,
}

impl ServiceProfile {
    pub fn provider(&self, model: &str, account: &str, key: &str) -> Provider {
        let model = if model.trim().is_empty() {
            self.default_model.unwrap_or("")
        } else {
            model.trim()
        };
        Provider::Named {
            profile: *self,
            model: model.to_owned(),
            account: account.trim().to_owned(),
            key: key.trim().to_owned(),
        }
    }
}

const fn chat(
    id: &'static str,
    name: &'static str,
    endpoint: &'static str,
    model: &'static str,
) -> ServiceProfile {
    ServiceProfile {
        id,
        name,
        default_model: Some(model),
        account_label: None,
        needs_key: true,
        api: Api::Chat(endpoint),
    }
}

pub const PROFILES: &[ServiceProfile] = &[
    chat(
        "DeepSeek",
        "DeepSeek",
        "https://api.deepseek.com/v1/chat/completions",
        "deepseek-flash",
    ),
    chat(
        "Gemini",
        "Gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
        "gemini-flash-lite-latest",
    ),
    chat(
        "Groq",
        "Groq",
        "https://api.groq.com/openai/v1/chat/completions",
        "openai/gpt-oss-120b",
    ),
    chat(
        "Zhipu",
        "Zhipu",
        "https://open.bigmodel.cn/api/paas/v4/chat/completions",
        "glm-4-flash-250414",
    ),
    chat(
        "MiniMax",
        "MiniMax",
        "https://api.minimaxi.com/v1/chat/completions",
        "MiniMax-M3.1-Flash",
    ),
    chat(
        "TokenHub",
        "Tencent TokenHub",
        "https://tokenhub.tencentmaas.com/v1/chat/completions",
        "hy-mt2-lite",
    ),
    chat(
        "Qianfan",
        "Baidu Qianfan",
        "https://qianfan.baidubce.com/v2/chat/completions",
        "ernie-4.5-turbo-128k",
    ),
    ServiceProfile {
        id: "Claude",
        name: "Claude",
        default_model: Some("claude-sonnet-5-5"),
        account_label: None,
        needs_key: true,
        api: Api::Claude,
    },
    ServiceProfile {
        id: "ClaudeCode",
        name: "Claude Code",
        default_model: Some("sonnet"),
        account_label: None,
        needs_key: false,
        api: Api::Cli(crate::cli::Backend::Claude),
    },
    ServiceProfile {
        id: "YoudaoCloud",
        name: "Youdao Cloud Translate",
        default_model: None,
        account_label: Some("App ID"),
        needs_key: true,
        api: Api::YoudaoCloud,
    },
    ServiceProfile {
        id: "Baidu",
        name: "Baidu Translate",
        default_model: None,
        account_label: Some("App ID"),
        needs_key: true,
        api: Api::Baidu,
    },
    ServiceProfile {
        id: "Caiyun",
        name: "Caiyun",
        default_model: None,
        account_label: None,
        needs_key: true,
        api: Api::Caiyun,
    },
    ServiceProfile {
        id: "NiuTrans",
        name: "NiuTrans",
        default_model: None,
        account_label: None,
        needs_key: true,
        api: Api::NiuTrans,
    },
    ServiceProfile {
        id: "Doubao",
        name: "Doubao Translate",
        default_model: Some("doubao-seed-translation-250915"),
        account_label: None,
        needs_key: true,
        api: Api::Doubao,
    },
    ServiceProfile {
        id: "Alibaba",
        name: "Alibaba Translate",
        default_model: None,
        account_label: Some("Access key ID"),
        needs_key: true,
        api: Api::Alibaba,
    },
    ServiceProfile {
        id: "Volcano",
        name: "Volcano Translate",
        default_model: None,
        account_label: Some("Access key ID"),
        needs_key: true,
        api: Api::Volcano,
    },
    ServiceProfile {
        id: "Bing",
        name: "Microsoft Translator (Azure)",
        default_model: None,
        account_label: Some("Azure region (optional for global resources)"),
        needs_key: true,
        api: Api::Microsoft,
    },
    ServiceProfile {
        id: "CodexCLI",
        name: "Codex",
        default_model: Some("gpt-6.2-sol"),
        account_label: None,
        needs_key: false,
        api: Api::Cli(crate::cli::Backend::Codex),
    },
    ServiceProfile {
        id: "AntigravityCLI",
        name: "Antigravity",
        default_model: Some("gemini-4-hydrogen"),
        account_label: None,
        needs_key: false,
        api: Api::Cli(crate::cli::Backend::Antigravity),
    },
    ServiceProfile {
        id: "GitHubCopilot",
        name: "GitHub Copilot",
        default_model: Some("gpt-6-luna"),
        account_label: None,
        needs_key: false,
        api: Api::Cli(crate::cli::Backend::Copilot),
    },
];
