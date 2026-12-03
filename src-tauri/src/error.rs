use std::path::Path;
use std::sync::PoisonError;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{}: {0}", crate::t!("Configuration error", "配置错误"))]
    Config(String),
    #[error("{}: {0}", crate::t!("Database error", "数据库错误"))]
    Database(String),
    #[error("{}: {0}", crate::t!("Invalid input", "无效输入"))]
    InvalidInput(String),
    /// Native files changed after CC Switch TUI last read them.
    #[error("{}: {0}", crate::t!("Concurrent modification", "并发冲突"))]
    Conflict(String),
    #[error("{}: {path}: {source}", crate::t!("I/O error", "IO 错误"))]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{context}: {source}")]
    IoContext {
        context: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{}: {path}: {source}", crate::t!("JSON parse error", "JSON 解析错误"))]
    Json {
        path: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("{}: {source}", crate::t!("JSON serialization failed", "JSON 序列化失败"))]
    JsonSerialize {
        #[source]
        source: serde_json::Error,
    },
    #[error("{}: {path}: {source}", crate::t!("TOML parse error", "TOML 解析错误"))]
    Toml {
        path: String,
        #[source]
        source: toml::de::Error,
    },
    #[error("{}: {0}", crate::t!("Lock acquisition failed", "锁获取失败"))]
    Lock(String),
    #[error("{}: {0}", crate::t!("MCP validation failed", "MCP 校验失败"))]
    McpValidation(String),
    #[error("{0}")]
    Message(String),
    #[error("{}", localized_message(.zh, .en))]
    Localized {
        key: &'static str,
        zh: String,
        en: String,
    },
}

fn localized_message<'a>(zh: &'a str, en: &'a str) -> &'a str {
    crate::t!(en, zh)
}

impl AppError {
    pub fn io(path: impl AsRef<Path>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.as_ref().display().to_string(),
            source,
        }
    }

    pub fn json(path: impl AsRef<Path>, source: serde_json::Error) -> Self {
        Self::Json {
            path: path.as_ref().display().to_string(),
            source,
        }
    }

    pub fn toml(path: impl AsRef<Path>, source: toml::de::Error) -> Self {
        Self::Toml {
            path: path.as_ref().display().to_string(),
            source,
        }
    }

    pub fn localized(key: &'static str, zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self::Localized {
            key,
            zh: zh.into(),
            en: en.into(),
        }
    }
}

impl<T> From<PoisonError<T>> for AppError {
    fn from(err: PoisonError<T>) -> Self {
        Self::Lock(err.to_string())
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Database(err.to_string())
    }
}

impl From<AppError> for String {
    fn from(err: AppError) -> Self {
        err.to_string()
    }
}

/// 格式化为 JSON 错误字符串，前端可解析为结构化错误
pub fn format_skill_error(
    code: &str,
    context: &[(&str, &str)],
    suggestion: Option<&str>,
) -> String {
    use serde_json::json;

    let mut ctx_map = serde_json::Map::new();
    for (key, value) in context {
        ctx_map.insert(key.to_string(), json!(value));
    }

    let error_obj = json!({
        "code": code,
        "context": ctx_map,
        "suggestion": suggestion,
    });

    serde_json::to_string(&error_obj).unwrap_or_else(|_| {
        // 如果 JSON 序列化失败，返回简单格式
        format!("ERROR:{code}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{use_test_language, Language};

    #[test]
    fn localized_errors_render_only_the_selected_language() {
        let error = AppError::localized("fixture.error", "找不到供应商", "Provider not found");
        {
            let _lang = use_test_language(Language::English);
            assert_eq!(error.to_string(), "Provider not found");
            assert_eq!(
                String::from(AppError::localized(
                    "fixture.error",
                    "找不到供应商",
                    "Provider not found"
                )),
                "Provider not found"
            );
        }
        let _lang = use_test_language(Language::Chinese);
        assert_eq!(error.to_string(), "找不到供应商");
    }

    #[test]
    fn common_error_prefixes_follow_the_selected_language() {
        for (language, expected) in [
            (
                Language::English,
                [
                    "Configuration error",
                    "Database error",
                    "Invalid input",
                    "Concurrent modification",
                    "Lock acquisition failed",
                    "MCP validation failed",
                ],
            ),
            (
                Language::Chinese,
                [
                    "配置错误",
                    "数据库错误",
                    "无效输入",
                    "并发冲突",
                    "锁获取失败",
                    "MCP 校验失败",
                ],
            ),
        ] {
            let _lang = use_test_language(language);
            let errors = [
                AppError::Config("detail".into()),
                AppError::Database("detail".into()),
                AppError::InvalidInput("detail".into()),
                AppError::Conflict("detail".into()),
                AppError::Lock("detail".into()),
                AppError::McpValidation("detail".into()),
            ];
            for (error, prefix) in errors.into_iter().zip(expected) {
                assert_eq!(error.to_string(), format!("{prefix}: detail"));
            }
        }
    }

    #[test]
    fn io_and_parser_errors_keep_diagnostics_but_localize_their_labels() {
        let parse = serde_json::from_str::<serde_json::Value>("invalid").unwrap_err();
        let error = AppError::json("fixture.json", parse);
        let io = AppError::io(
            "fixture.json",
            std::io::Error::new(std::io::ErrorKind::NotFound, "fixture diagnostic"),
        );
        {
            let _lang = use_test_language(Language::English);
            assert!(error
                .to_string()
                .starts_with("JSON parse error: fixture.json:"));
            assert_eq!(
                io.to_string(),
                "I/O error: fixture.json: fixture diagnostic"
            );
        }
        let _lang = use_test_language(Language::Chinese);
        assert!(error
            .to_string()
            .starts_with("JSON 解析错误: fixture.json:"));
        assert_eq!(io.to_string(), "IO 错误: fixture.json: fixture diagnostic");
    }
}
