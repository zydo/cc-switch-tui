//! 官方供应商种子数据
//!
//! 启动时调用 `Database::init_default_official_providers` 把这些条目
//! 写入 `providers` 表，让所有用户都能看到一个"一键切回官方"的入口。

use crate::app_config::AppType;

pub(crate) struct OfficialProviderSeed {
    pub id: &'static str,
    pub app_type: AppType,
    pub name: &'static str,
    pub website_url: &'static str,
    pub icon: &'static str,
    pub icon_color: &'static str,
    pub settings_config_json: &'static str,
}

pub(crate) const OFFICIAL_SEEDS: &[OfficialProviderSeed] = &[
    OfficialProviderSeed {
        id: "agy-official",
        app_type: AppType::Agy,
        name: "Antigravity CLI Sign On",
        website_url: "https://antigravity.google",
        icon: "antigravity",
        icon_color: "#4285F4",
        settings_config_json: r#"{"env":{},"config":{}}"#,
    },
    OfficialProviderSeed {
        id: "claude-official",
        app_type: AppType::Claude,
        name: "Claude Code Sign On",
        website_url: "https://www.anthropic.com/claude-code",
        icon: "anthropic",
        icon_color: "#D4915D",
        settings_config_json: r#"{"env":{}}"#,
    },
    OfficialProviderSeed {
        id: "codex-official",
        app_type: AppType::Codex,
        name: "Codex Sign On",
        website_url: "https://chatgpt.com/codex",
        icon: "openai",
        icon_color: "#00A67E",
        settings_config_json: r#"{"auth":{},"config":""}"#,
    },
    OfficialProviderSeed {
        id: "gemini-official",
        app_type: AppType::Gemini,
        name: "Gemini CLI Sign On",
        website_url: "https://ai.google.dev/",
        icon: "gemini",
        icon_color: "#4285F4",
        settings_config_json: r#"{"env":{},"config":{}}"#,
    },
    OfficialProviderSeed {
        id: "grokbuild-official",
        app_type: AppType::GrokBuild,
        name: "Grok Sign On",
        website_url: "https://x.ai/grok",
        icon: "grok",
        icon_color: "currentColor",
        // 空 config = 不写自定义模型表，Grok CLI 回落到自带的 xAI OAuth 登录
        settings_config_json: r#"{"config":""}"#,
    },
];

pub(crate) fn is_official_seed_id(id: &str) -> bool {
    OFFICIAL_SEEDS.iter().any(|seed| seed.id == id)
}

#[cfg(test)]
mod seed_name_tests {
    #[test]
    fn seed_cards_carry_their_sign_on_names() {
        for seed in super::OFFICIAL_SEEDS {
            let login = crate::domain::Credential::AppLogin {
                app: seed.app_type.clone(),
            };
            assert_eq!(
                Some(seed.name),
                crate::domain::sign_on_name(&login),
                "{}",
                seed.id
            );
        }
    }
}
