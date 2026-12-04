#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ThirdPartyProviderPreset {
    pub(crate) id: &'static str,
    pub(crate) provider_name: &'static str,
    pub(crate) chip_label: &'static str,
    pub(crate) website_url: &'static str,
    pub(crate) register_url: &'static str,
    pub(crate) claude_api_key_field: ClaudeApiKeyField,
    pub(crate) claude_base_url: &'static str,
    pub(crate) codex_base_url: &'static str,
    pub(crate) gemini_base_url: &'static str,
    pub(crate) opencode_base_url: &'static str,
    pub(crate) openclaw_base_url: &'static str,
    pub(crate) hermes_base_url: &'static str,
}

pub(crate) const API88: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "88api",
    provider_name: "88API",
    chip_label: "88API",
    website_url: "https://88api.ai",
    register_url: "https://88api.ai",
    claude_api_key_field: ClaudeApiKeyField::AuthToken,
    claude_base_url: "https://api.88api.ai",
    codex_base_url: "https://api.88api.ai/v1",
    gemini_base_url: "https://api.88api.ai",
    opencode_base_url: "https://api.88api.ai/v1",
    openclaw_base_url: "https://api.88api.ai",
    hermes_base_url: "https://api.88api.ai",
};

// Protocol endpoints: https://docs.apimart.ai/cn
pub(crate) const APIMART: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "apimart",
    provider_name: "APIMart",
    chip_label: "APIMart",
    website_url: "https://apimart.ai",
    register_url: "https://apimart.ai",
    claude_api_key_field: ClaudeApiKeyField::ApiKey,
    claude_base_url: "https://api.apimart.ai",
    codex_base_url: "https://api.apimart.ai/v1",
    gemini_base_url: "https://api.apimart.ai",
    opencode_base_url: "https://api.apimart.ai/v1",
    openclaw_base_url: "https://api.apimart.ai/v1",
    hermes_base_url: "https://api.apimart.ai/v1",
};

pub(crate) const CLAUDE_API: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "claudeapi",
    provider_name: "ClaudeAPI",
    chip_label: "ClaudeAPI",
    website_url: "https://www.apito.ai",
    register_url: "https://www.apito.ai",
    claude_api_key_field: ClaudeApiKeyField::AuthToken,
    claude_base_url: "https://gw.apito.ai",
    codex_base_url: "",
    gemini_base_url: "",
    opencode_base_url: "",
    openclaw_base_url: "",
    hermes_base_url: "",
};

pub(crate) const PACKY_CODE: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "packycode",
    provider_name: "PackyCode",
    chip_label: "PackyCode",
    website_url: "https://www.packyapi.com",
    register_url: "https://www.packyapi.com",
    claude_api_key_field: ClaudeApiKeyField::AuthToken,
    claude_base_url: "https://www.packyapi.ai",
    codex_base_url: "https://www.packyapi.ai/v1",
    gemini_base_url: "https://www.packyapi.ai",
    opencode_base_url: "https://www.packyapi.ai/v1",
    openclaw_base_url: "https://www.packyapi.ai",
    hermes_base_url: "https://www.packyapi.ai",
};

pub(crate) const CUBENCE: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "cubence",
    provider_name: "Cubence",
    chip_label: "Cubence",
    website_url: "https://cubence.com",
    register_url: "https://cubence.com",
    claude_api_key_field: ClaudeApiKeyField::AuthToken,
    claude_base_url: "https://api.cubence.com",
    codex_base_url: "https://api.cubence.com/v1",
    gemini_base_url: "https://api.cubence.com",
    opencode_base_url: "https://api.cubence.com/v1",
    openclaw_base_url: "https://api.cubence.com",
    hermes_base_url: "https://api.cubence.com",
};

pub(crate) const OPENMODEL: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "openmodel",
    provider_name: "OpenModel",
    chip_label: "OpenModel",
    website_url: "https://www.openmodel.ai",
    register_url: "https://www.openmodel.ai",
    claude_api_key_field: ClaudeApiKeyField::AuthToken,
    claude_base_url: "https://api.openmodel.ai",
    codex_base_url: "https://api.openmodel.ai/v1",
    gemini_base_url: "https://api.openmodel.ai",
    opencode_base_url: "https://api.openmodel.ai/v1",
    openclaw_base_url: "https://api.openmodel.ai",
    hermes_base_url: "https://api.openmodel.ai",
};

pub(crate) const RUN_API: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "runapi",
    provider_name: "RunAPI",
    chip_label: "RunAPI",
    website_url: "https://runapi.co",
    register_url: "https://runapi.co",
    claude_api_key_field: ClaudeApiKeyField::AuthToken,
    claude_base_url: "https://runapi.co",
    codex_base_url: "https://runapi.co/v1",
    gemini_base_url: "",
    opencode_base_url: "https://runapi.co",
    openclaw_base_url: "https://runapi.co",
    hermes_base_url: "https://runapi.co",
};

pub(crate) const AI_CODE_MIRROR: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "aicodemirror",
    provider_name: "AICodeMirror",
    chip_label: "AICodeMirror",
    website_url: "https://www.aicodemirror.ai",
    register_url: "https://www.aicodemirror.ai",
    claude_api_key_field: ClaudeApiKeyField::AuthToken,
    claude_base_url: "https://api.aicodemirror.ai/api/claudecode",
    codex_base_url: "https://api.aicodemirror.ai/api/codex/backend-api/codex",
    gemini_base_url: "https://api.aicodemirror.ai/api/gemini",
    opencode_base_url: "https://api.aicodemirror.ai/api/claudecode",
    openclaw_base_url: "https://api.aicodemirror.ai/api/claudecode",
    hermes_base_url: "https://api.aicodemirror.ai/api/claudecode",
};

pub(crate) const PATEWAY_AI: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "patewayai",
    provider_name: "PatewayAI",
    chip_label: "PatewayAI",
    website_url: "https://pateway.ai",
    register_url: "https://pateway.ai",
    claude_api_key_field: ClaudeApiKeyField::ApiKey,
    claude_base_url: "https://api.pateway.ai",
    codex_base_url: "https://api.pateway.ai/v1",
    gemini_base_url: "",
    opencode_base_url: "",
    openclaw_base_url: "",
    hermes_base_url: "",
};

pub(crate) const DDS: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "dds",
    provider_name: "DDS",
    chip_label: "DDS",
    website_url: "https://www.ddshub.cc",
    register_url: "https://www.ddshub.cc",
    claude_api_key_field: ClaudeApiKeyField::AuthToken,
    claude_base_url: "https://www.ddshub.cc",
    codex_base_url: "https://www.ddshub.cc",
    gemini_base_url: "",
    opencode_base_url: "",
    openclaw_base_url: "",
    hermes_base_url: "",
};

pub(crate) const QINIU: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "qiniu",
    provider_name: "Qiniu",
    chip_label: "Qiniu",
    website_url: "https://www.qiniu.com",
    register_url: "https://www.qiniu.com",
    claude_api_key_field: ClaudeApiKeyField::AuthToken,
    claude_base_url: "https://api.qnaigc.com",
    codex_base_url: "https://api.qnaigc.com/bypass/openai/v1",
    gemini_base_url: "https://api.qnaigc.com/bypass/vertex",
    opencode_base_url: "https://api.qnaigc.com/v1",
    openclaw_base_url: "https://api.qnaigc.com/v1",
    hermes_base_url: "https://api.qnaigc.com/v1",
};

pub(crate) const FENNO: ThirdPartyProviderPreset = ThirdPartyProviderPreset {
    id: "fenno",
    provider_name: "FennoAI",
    chip_label: "FennoAI",
    website_url: "https://api.fenno.ai",
    register_url: "https://api.fenno.ai",
    claude_api_key_field: ClaudeApiKeyField::AuthToken,
    claude_base_url: "https://api.fenno.ai",
    codex_base_url: "https://api.fenno.ai",
    gemini_base_url: "",
    opencode_base_url: "https://api.fenno.ai/v1",
    openclaw_base_url: "https://api.fenno.ai/v1",
    hermes_base_url: "https://api.fenno.ai/v1",
};

pub(crate) const THIRD_PARTY_PROVIDER_PRESETS: [ThirdPartyProviderPreset; 12] = [
    API88,
    APIMART,
    CUBENCE,
    OPENMODEL,
    PACKY_CODE,
    DDS,
    RUN_API,
    AI_CODE_MIRROR,
    CLAUDE_API,
    QINIU,
    PATEWAY_AI,
    FENNO,
];

const CLAUDE_THIRD_PARTY_PRESETS: [ThirdPartyProviderPreset; 12] = [
    API88,
    APIMART,
    CUBENCE,
    OPENMODEL,
    PACKY_CODE,
    DDS,
    RUN_API,
    AI_CODE_MIRROR,
    CLAUDE_API,
    QINIU,
    PATEWAY_AI,
    FENNO,
];
const CODEX_THIRD_PARTY_PRESETS: [ThirdPartyProviderPreset; 11] = [
    API88,
    APIMART,
    CUBENCE,
    OPENMODEL,
    PACKY_CODE,
    DDS,
    RUN_API,
    AI_CODE_MIRROR,
    QINIU,
    PATEWAY_AI,
    FENNO,
];
const GEMINI_THIRD_PARTY_PRESETS: [ThirdPartyProviderPreset; 7] = [
    API88,
    APIMART,
    CUBENCE,
    OPENMODEL,
    PACKY_CODE,
    AI_CODE_MIRROR,
    QINIU,
];
const ADDITIVE_THIRD_PARTY_PRESETS: [ThirdPartyProviderPreset; 9] = [
    API88,
    APIMART,
    CUBENCE,
    OPENMODEL,
    PACKY_CODE,
    RUN_API,
    AI_CODE_MIRROR,
    QINIU,
    FENNO,
];

pub(crate) fn third_party_provider_preset(id: &str) -> Option<ThirdPartyProviderPreset> {
    THIRD_PARTY_PROVIDER_PRESETS
        .iter()
        .copied()
        .find(|preset| preset.id == id)
}

pub(crate) fn third_party_provider_presets_for_app(
    app_type: &AppType,
) -> &'static [ThirdPartyProviderPreset] {
    match app_type {
        AppType::Claude => &CLAUDE_THIRD_PARTY_PRESETS,
        AppType::Codex => &CODEX_THIRD_PARTY_PRESETS,
        AppType::Gemini | AppType::Agy => &GEMINI_THIRD_PARTY_PRESETS,
        AppType::OpenCode | AppType::Hermes | AppType::OpenClaw => &ADDITIVE_THIRD_PARTY_PRESETS,
        AppType::GrokBuild => &[PACKY_CODE],
        AppType::Pi => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packycode_uses_neutral_website_and_original_api_hosts() {
        assert_eq!(PACKY_CODE.website_url, "https://www.packyapi.com");
        assert_eq!(PACKY_CODE.register_url, "https://www.packyapi.com");
        assert_eq!(PACKY_CODE.claude_base_url, "https://www.packyapi.ai");
        assert_eq!(PACKY_CODE.codex_base_url, "https://www.packyapi.ai/v1");
        assert_eq!(PACKY_CODE.gemini_base_url, "https://www.packyapi.ai");
        assert_eq!(PACKY_CODE.opencode_base_url, "https://www.packyapi.ai/v1");
        assert_eq!(PACKY_CODE.hermes_base_url, "https://www.packyapi.ai");
        assert_eq!(PACKY_CODE.openclaw_base_url, "https://www.packyapi.ai");
    }

    #[test]
    fn aicodemirror_uses_neutral_website_and_original_api_hosts() {
        assert_eq!(AI_CODE_MIRROR.website_url, "https://www.aicodemirror.ai");
        assert_eq!(AI_CODE_MIRROR.register_url, "https://www.aicodemirror.ai");
        assert_eq!(
            AI_CODE_MIRROR.claude_base_url,
            "https://api.aicodemirror.ai/api/claudecode"
        );
        assert_eq!(
            AI_CODE_MIRROR.codex_base_url,
            "https://api.aicodemirror.ai/api/codex/backend-api/codex"
        );
        assert_eq!(
            AI_CODE_MIRROR.gemini_base_url,
            "https://api.aicodemirror.ai/api/gemini"
        );
        assert_eq!(
            AI_CODE_MIRROR.opencode_base_url,
            "https://api.aicodemirror.ai/api/claudecode"
        );
        assert_eq!(
            AI_CODE_MIRROR.hermes_base_url,
            "https://api.aicodemirror.ai/api/claudecode"
        );
        assert_eq!(
            AI_CODE_MIRROR.openclaw_base_url,
            "https://api.aicodemirror.ai/api/claudecode"
        );
    }

    #[test]
    fn openmodel_uses_neutral_website_and_protocol_specific_api_hosts() {
        assert_eq!(OPENMODEL.website_url, "https://www.openmodel.ai");
        assert_eq!(OPENMODEL.register_url, OPENMODEL.website_url);
        assert_eq!(OPENMODEL.claude_base_url, "https://api.openmodel.ai");
        assert_eq!(OPENMODEL.codex_base_url, "https://api.openmodel.ai/v1");
        assert_eq!(OPENMODEL.gemini_base_url, "https://api.openmodel.ai");
        assert_eq!(OPENMODEL.opencode_base_url, "https://api.openmodel.ai/v1");
        assert_eq!(OPENMODEL.hermes_base_url, "https://api.openmodel.ai");
        assert_eq!(OPENMODEL.openclaw_base_url, "https://api.openmodel.ai");
    }

    #[test]
    fn patewayai_uses_neutral_website_and_original_provider_settings() {
        assert_eq!(PATEWAY_AI.website_url, "https://pateway.ai");
        assert_eq!(PATEWAY_AI.register_url, "https://pateway.ai");
        assert_eq!(PATEWAY_AI.claude_api_key_field, ClaudeApiKeyField::ApiKey);
        assert_eq!(PATEWAY_AI.claude_base_url, "https://api.pateway.ai");
        assert_eq!(PATEWAY_AI.codex_base_url, "https://api.pateway.ai/v1");
        assert!(PATEWAY_AI.gemini_base_url.is_empty());
        assert!(PATEWAY_AI.opencode_base_url.is_empty());
        assert!(PATEWAY_AI.hermes_base_url.is_empty());
        assert!(PATEWAY_AI.openclaw_base_url.is_empty());
    }

    #[test]
    fn additive_apps_share_one_third_party_support_matrix() {
        let expected = [
            "88api",
            "apimart",
            "cubence",
            "openmodel",
            "packycode",
            "runapi",
            "aicodemirror",
            "qiniu",
            "fenno",
        ];
        for app_type in [AppType::OpenCode, AppType::Hermes, AppType::OpenClaw] {
            let ids = third_party_provider_presets_for_app(&app_type)
                .iter()
                .map(|preset| preset.id)
                .collect::<Vec<_>>();
            assert_eq!(ids, expected);
        }
    }

    #[test]
    fn api88_is_the_first_third_party_for_every_supported_app() {
        for app_type in [
            AppType::Claude,
            AppType::Codex,
            AppType::Gemini,
            AppType::OpenCode,
            AppType::Hermes,
            AppType::OpenClaw,
        ] {
            assert_eq!(
                third_party_provider_presets_for_app(&app_type)
                    .first()
                    .map(|preset| preset.id),
                Some("88api"),
                "88API should be the first third_party preset for {app_type:?}"
            );
        }
    }
}
use crate::app_config::AppType;
use crate::provider::ClaudeApiKeyField;

/// Native 88API settings from cc-switch; CLI credentials are populated by the existing form.
pub(crate) fn api88_settings(app: &AppType) -> serde_json::Value {
    let presets: serde_json::Value = serde_json::from_str(include_str!("presets/88api.json"))
        .expect("bundled 88API presets must be valid JSON");
    presets[app.as_str()].clone()
}
