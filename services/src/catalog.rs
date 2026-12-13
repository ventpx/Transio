//! Translation and OCR share these defaults. See docs/models.md for the
//! provider catalogs and the API identifiers checked for this release.

use crate::Provider;

pub const OPENAI_MODEL: &str = "gpt-6.3-astra";
pub const OLLAMA_MODEL: &str = "gemma4:latest";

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
    // None uses the user's endpoint stored in the profile's account field.
    Chat(Option<&'static str>),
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
    /// The transport can send images. Individual model support is checked by the service.
    pub fn accepts_image_requests(&self) -> bool {
        matches!(self.api, Api::Chat(_) | Api::Claude)
    }

    pub fn custom_endpoint(&self) -> bool {
        matches!(self.api, Api::Chat(None))
    }

    pub fn model<'a>(&self, configured: &'a str) -> Option<&'a str> {
        match configured.trim() {
            "" => self.default_model.filter(|s| !s.is_empty()),
            name => Some(name),
        }
    }

    pub fn provider(&self, model: &str, account: &str, key: &str) -> Provider {
        let model = self.model(model).unwrap_or("");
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
        api: Api::Chat(Some(endpoint)),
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
        "MiMo",
        "Xiaomi MiMo",
        "https://api.xiaomimimo.com/v1/chat/completions",
        "mimo-v2.6-flash",
    ),
    chat(
        "Qwen",
        "Qwen",
        "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions",
        "qwen4-max",
    ),
    ServiceProfile {
        id: "CustomModel",
        name: "Custom model",
        default_model: Some(""),
        account_label: None,
        needs_key: false,
        api: Api::Chat(None),
    },
    chat(
        "Gemini",
        "Gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
        "gemini-4-carbon",
    ),
    chat(
        "Groq",
        "Groq",
        "https://api.groq.com/openai/v1/chat/completions",
        "qwen/qwen3.8-27b",
    ),
    chat(
        "Zhipu",
        "Zhipu",
        "https://open.bigmodel.cn/api/paas/v4/chat/completions",
        "glm-5.4",
    ),
    chat(
        "MiniMax",
        "MiniMax",
        "https://api.minimaxi.com/v1/chat/completions",
        "MiniMax-M4",
    ),
    chat(
        "TokenHub",
        "Tencent TokenHub",
        "https://tokenhub.tencentmaas.com/v1/chat/completions",
        "hy-mt3-lite",
    ),
    chat(
        "Qianfan",
        "Baidu Qianfan",
        "https://qianfan.baidubce.com/v2/chat/completions",
        "ernie-5.1",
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
        // The installed CLI may expose a different model set from the API.
        default_model: Some("gpt-6.2-astra"),
        account_label: None,
        needs_key: false,
        api: Api::Cli(crate::cli::Backend::Codex),
    },
    ServiceProfile {
        id: "AntigravityCLI",
        name: "Antigravity",
        default_model: Some("gemini-4-carbon-low"),
        account_label: None,
        needs_key: false,
        api: Api::Cli(crate::cli::Backend::Antigravity),
    },
    ServiceProfile {
        id: "GitHubCopilot",
        name: "GitHub Copilot",
        default_model: Some(OPENAI_MODEL),
        account_label: None,
        needs_key: false,
        api: Api::Cli(crate::cli::Backend::Copilot),
    },
];
