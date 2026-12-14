//! Official vendor names for providers found in an app's own config.
//!
//! Apps such as Hermes, OpenCode, OpenClaw and Pi key their providers by a
//! lowercase id (`deepseek`), and an app's current config is imported as
//! "default". A provider made from such a config gets the vendor's own name,
//! written the way the vendor writes it ("DeepSeek"); names a user chose are
//! kept.

/// A vendor: its official name, the ids apps key it by, and its API hosts.
struct Brand {
    name: &'static str,
    ids: &'static [&'static str],
    hosts: &'static [&'static str],
}

const BRANDS: &[Brand] = &[
    Brand {
        name: "DeepSeek",
        ids: &["deepseek"],
        hosts: &["api.deepseek.com"],
    },
    Brand {
        name: "Zhipu GLM",
        ids: &["zhipu", "zhipuglm", "glm", "bigmodel"],
        hosts: &["open.bigmodel.cn"],
    },
    Brand {
        name: "Zhipu GLM en",
        ids: &["zai", "glmen", "zhipuglmen"],
        hosts: &["api.z.ai"],
    },
    Brand {
        name: "Kimi",
        ids: &["kimi", "moonshot"],
        hosts: &["api.moonshot.cn", "api.moonshot.ai", "api.kimi.com"],
    },
    Brand {
        name: "Qwen",
        ids: &["qwen", "dashscope"],
        hosts: &["dashscope.aliyuncs.com", "dashscope-intl.aliyuncs.com"],
    },
    Brand {
        name: "MiniMax",
        ids: &["minimax"],
        hosts: &["api.minimax.io", "api.minimaxi.com"],
    },
    Brand {
        name: "OpenRouter",
        ids: &["openrouter"],
        hosts: &["openrouter.ai"],
    },
    Brand {
        name: "ModelScope",
        ids: &["modelscope"],
        hosts: &["api-inference.modelscope.cn"],
    },
    Brand {
        name: "Xiaomi MiMo",
        ids: &["xiaomi", "mimo", "xiaomimimo"],
        hosts: &["api.xiaomimimo.com"],
    },
    Brand {
        name: "Claude API",
        ids: &["anthropic", "claude"],
        hosts: &["api.anthropic.com"],
    },
    Brand {
        name: "OpenAI API",
        ids: &["openai"],
        hosts: &["api.openai.com"],
    },
    Brand {
        name: "Grok API",
        ids: &["xai", "grok"],
        hosts: &["api.x.ai"],
    },
    Brand {
        name: "Gemini API",
        ids: &["gemini", "google"],
        hosts: &["generativelanguage.googleapis.com"],
    },
];

fn squash(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The vendor's own name for a provider found in an app's config under
/// `name` at `base_url`, or `None` to keep `name`:
/// - a name that is the vendor's id however it is written (`deepseek`,
///   `Deepseek`), or a lowercase name that starts with it
///   (`deepseek-flash[1M]`, the model an app named it after);
/// - "default" (an app's imported current config) at the vendor's host.
pub fn official_name(name: &str, base_url: Option<&str>) -> Option<&'static str> {
    let trimmed = name.trim();
    let squashed = squash(trimmed);
    let host = base_url
        .and_then(|url| url::Url::parse(url.trim()).ok())
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase));
    let at_vendor = |brand: &Brand| {
        host.as_deref().is_some_and(|host| {
            brand
                .hosts
                .iter()
                .any(|known| host == *known || host.ends_with(&format!(".{known}")))
        })
    };
    // Named by the vendor's id: only at the vendor's own address (or none),
    // so a relay an app keys as `openai` keeps its name.
    if let Some(brand) = BRANDS.iter().find(|brand| {
        (host.is_none() || at_vendor(brand))
            && brand.ids.iter().any(|id| {
                squashed == *id
                    || trimmed.strip_prefix(id).is_some_and(|rest| {
                        rest.chars()
                            .next()
                            .is_some_and(|c| !c.is_ascii_alphanumeric())
                    })
            })
    }) {
        return (brand.name != trimmed).then_some(brand.name);
    }
    if !(trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default")) {
        return None;
    }
    BRANDS
        .iter()
        .find(|brand| at_vendor(brand))
        .map(|brand| brand.name)
}

/// Give `provider`, found in `app`'s own config, the vendor's own name.
pub fn adopt_official_name(
    app: &crate::app_config::AppType,
    provider: &mut crate::provider::Provider,
) {
    let base_url = crate::pool::apps::extract(app, provider).base_url;
    if let Some(name) = official_name(&provider.name, base_url.as_deref()) {
        provider.name = name.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::official_name;

    #[test]
    fn imported_names_take_the_vendors_own_spelling() {
        assert_eq!(official_name("deepseek", None), Some("DeepSeek"));
        assert_eq!(official_name("Deepseek", None), Some("DeepSeek"));
        assert_eq!(official_name("deepseek-flash[1M]", None), Some("DeepSeek"));
        assert_eq!(official_name("DeepSeek", None), None);
        assert_eq!(
            official_name("default", Some("https://api.deepseek.com/anthropic")),
            Some("DeepSeek")
        );
        assert_eq!(
            official_name("default", Some("https://api.x.ai/v1")),
            Some("Grok API")
        );
        assert_eq!(official_name("openrouter", None), Some("OpenRouter"));
        assert_eq!(
            official_name("deepseek", Some("https://api.deepseek.com")),
            Some("DeepSeek")
        );
        // A relay an app keys by a vendor's id keeps its name.
        assert_eq!(
            official_name("openai", Some("https://api.example.com/v1")),
            None
        );
        // A name the user chose stays.
        assert_eq!(official_name("My DeepSeek relay", None), None);
        assert_eq!(
            official_name("work", Some("https://api.deepseek.com")),
            None
        );
        assert_eq!(
            official_name("default", Some("https://relay.example.com")),
            None
        );
        assert_eq!(official_name("glm-5.3", None), Some("Zhipu GLM"));
        assert_eq!(official_name("glmish", None), None);
    }
}
