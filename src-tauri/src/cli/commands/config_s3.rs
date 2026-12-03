use clap::Subcommand;

use crate::cli::ui::{highlight, info, success, warning};
use crate::error::AppError;
use crate::services::S3SyncService;
use crate::settings::{get_s3_sync_settings, set_s3_sync_settings, S3SyncSettings};

#[derive(Subcommand, Debug, Clone)]
pub enum S3Command {
    /// Show current S3 sync settings
    #[command(about = crate::t!("Show current S3 sync settings", "显示当前 S3 同步设置"), long_about = crate::t!("Show current S3 sync settings", "显示当前 S3 同步设置"))]
    Show,

    /// Create or update S3 sync settings
    #[command(about = crate::t!("Create or update S3 sync settings", "创建或更新 S3 同步设置"), long_about = crate::t!("Create or update S3 sync settings", "创建或更新 S3 同步设置"))]
    Set {
        #[arg(long)]
        region: Option<String>,

        #[arg(long)]
        bucket: Option<String>,

        #[arg(long)]
        access_key_id: Option<String>,

        #[arg(long)]
        secret_access_key: Option<String>,

        #[arg(long)]
        endpoint: Option<String>,

        #[arg(long)]
        remote_root: Option<String>,

        #[arg(long)]
        profile: Option<String>,

        #[arg(long, conflicts_with = "disable")]
        enable: bool,

        #[arg(long, conflicts_with = "enable")]
        disable: bool,
    },

    /// Clear stored S3 sync settings
    #[command(about = crate::t!("Clear stored S3 sync settings", "清除已保存的 S3 同步设置"), long_about = crate::t!("Clear stored S3 sync settings", "清除已保存的 S3 同步设置"))]
    Clear,

    /// Check whether the current S3 settings can connect successfully
    #[command(about = crate::t!("Check whether the current S3 settings can connect successfully", "检查当前 S3 设置是否能成功连接"), long_about = crate::t!("Check whether the current S3 settings can connect successfully", "检查当前 S3 设置是否能成功连接"))]
    CheckConnection,

    /// Upload the current local snapshot to S3
    #[command(about = crate::t!("Upload the current local snapshot to S3", "将当前本地快照上传到 S3"), long_about = crate::t!("Upload the current local snapshot to S3", "将当前本地快照上传到 S3"))]
    Upload,

    /// Download the current remote snapshot from S3
    #[command(about = crate::t!("Download the current remote snapshot from S3", "从 S3 下载当前远程快照"), long_about = crate::t!("Download the current remote snapshot from S3", "从 S3 下载当前远程快照"))]
    Download,
}

pub fn execute(command: S3Command) -> Result<(), AppError> {
    match command {
        S3Command::Show => show(),
        S3Command::Set {
            region,
            bucket,
            access_key_id,
            secret_access_key,
            endpoint,
            remote_root,
            profile,
            enable,
            disable,
        } => set(
            region,
            bucket,
            access_key_id,
            secret_access_key,
            endpoint,
            remote_root,
            profile,
            enable,
            disable,
        ),
        S3Command::Clear => clear(),
        S3Command::CheckConnection => check_connection(),
        S3Command::Upload => upload(),
        S3Command::Download => download(),
    }
}

fn show() -> Result<(), AppError> {
    let Some(settings) = get_s3_sync_settings() else {
        println!(
            "{}",
            info(crate::t!("S3 sync is not configured.", "S3 同步尚未配置。"))
        );
        return Ok(());
    };

    println!(
        "{}",
        highlight(crate::t!("S3 Compatible Sync", "S3 兼容同步"))
    );
    println!("{}", "═".repeat(60));
    println!(
        "{}",
        crate::t!(
            format!("Enabled:           {}", yes_no(settings.enabled)),
            format!("已启用：           {}", yes_no(settings.enabled))
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Region:            {}", blank_as_na(&settings.region)),
            format!("区域：             {}", blank_as_na(&settings.region))
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Bucket:            {}", blank_as_na(&settings.bucket)),
            format!("存储桶：           {}", blank_as_na(&settings.bucket))
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Access Key ID:     {}",
                blank_as_na(&settings.access_key_id)
            ),
            format!(
                "访问密钥 ID：      {}",
                blank_as_na(&settings.access_key_id)
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Secret Access Key: {}",
                blank_as_na(&settings.secret_access_key)
            ),
            format!(
                "秘密访问密钥：     {}",
                blank_as_na(&settings.secret_access_key)
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Endpoint:          {}", blank_as_aws(&settings.endpoint)),
            format!("端点：             {}", blank_as_aws(&settings.endpoint))
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Remote Root:       {}", settings.remote_root),
            format!("远程根目录：       {}", settings.remote_root)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Profile:           {}", settings.profile),
            format!("配置档：           {}", settings.profile)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Last Sync:         {}",
                settings
                    .status
                    .last_sync_at
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| crate::t!("N/A", "无").to_string())
            ),
            format!(
                "上次同步：         {}",
                settings
                    .status
                    .last_sync_at
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| crate::t!("N/A", "无").to_string())
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Last Error:        {}",
                settings
                    .status
                    .last_error
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or(crate::t!("N/A", "无"))
            ),
            format!(
                "最近错误：         {}",
                settings
                    .status
                    .last_error
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or(crate::t!("N/A", "无"))
            )
        )
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn set(
    region: Option<String>,
    bucket: Option<String>,
    access_key_id: Option<String>,
    secret_access_key: Option<String>,
    endpoint: Option<String>,
    remote_root: Option<String>,
    profile: Option<String>,
    enable: bool,
    disable: bool,
) -> Result<(), AppError> {
    let settings = merged_settings(
        get_s3_sync_settings(),
        region,
        bucket,
        access_key_id,
        secret_access_key,
        endpoint,
        remote_root,
        profile,
        enable,
        disable,
    );
    set_s3_sync_settings(Some(settings))?;
    println!(
        "{}",
        success(crate::t!("✓ S3 settings saved.", "✓ S3 设置已保存。"))
    );
    Ok(())
}

fn clear() -> Result<(), AppError> {
    set_s3_sync_settings(None)?;
    println!(
        "{}",
        success(crate::t!("✓ S3 settings cleared.", "✓ S3 设置已清空。"))
    );
    Ok(())
}

fn check_connection() -> Result<(), AppError> {
    S3SyncService::check_connection()?;
    println!(
        "{}",
        success(crate::t!("✓ S3 connection succeeded.", "✓ S3 连接成功。"))
    );
    Ok(())
}

fn upload() -> Result<(), AppError> {
    let summary = S3SyncService::upload()?;
    println!("{}", success(&summary.message));
    Ok(())
}

fn download() -> Result<(), AppError> {
    let (summary, post_sync_warning) = S3SyncService::download_with_warning()?;
    if let Some(error) = &post_sync_warning {
        let en = format!("Live config sync after S3 restore failed: {error}");
        let zh = format!("S3 恢复后同步 live 配置失败: {error}");
        println!("{}", warning(crate::t!(&en, &zh)));
    }
    println!("{}", success(&summary.message));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn merged_settings(
    current: Option<S3SyncSettings>,
    region: Option<String>,
    bucket: Option<String>,
    access_key_id: Option<String>,
    secret_access_key: Option<String>,
    endpoint: Option<String>,
    remote_root: Option<String>,
    profile: Option<String>,
    enable: bool,
    disable: bool,
) -> S3SyncSettings {
    let mut settings = current.unwrap_or_default();
    if let Some(value) = region {
        settings.region = value;
    }
    if let Some(value) = bucket {
        settings.bucket = value;
    }
    if let Some(value) = access_key_id {
        settings.access_key_id = value;
    }
    if let Some(value) = secret_access_key {
        settings.secret_access_key = value;
    }
    if let Some(value) = endpoint {
        settings.endpoint = value;
    }
    if let Some(value) = remote_root {
        settings.remote_root = value;
    }
    if let Some(value) = profile {
        settings.profile = value;
    }
    if enable {
        settings.enabled = true;
    }
    if disable {
        settings.enabled = false;
    }
    // A CLI process is not resident, so this release must not persist a toggle
    // that has no worker behind it.
    settings.auto_sync = false;
    settings
}

fn yes_no(value: bool) -> &'static str {
    if value {
        crate::t!("yes", "是")
    } else {
        crate::t!("no", "否")
    }
}

fn blank_as_na(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        crate::t!("N/A", "无")
    } else {
        trimmed
    }
}

fn blank_as_aws(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        crate::t!("AWS default", "AWS 默认值")
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::merged_settings;
    use crate::settings::{S3SyncSettings, WebDavSyncStatus};

    #[test]
    fn sync_display_values_follow_language_without_changing_user_values() {
        for (language, yes, no, missing) in [
            (crate::i18n::Language::English, "yes", "no", "N/A"),
            (crate::i18n::Language::Chinese, "是", "否", "无"),
        ] {
            let _lang = crate::i18n::use_test_language(language);
            assert_eq!(super::yes_no(true), yes);
            assert_eq!(super::yes_no(false), no);
            assert_eq!(super::blank_as_na("  "), missing);
            assert_eq!(super::blank_as_na(" user-value "), "user-value");
        }
    }

    #[test]
    fn merged_settings_updates_only_supplied_fields_and_preserves_status() {
        let current = S3SyncSettings {
            enabled: false,
            auto_sync: true,
            region: "us-east-1".to_string(),
            bucket: "old-bucket".to_string(),
            access_key_id: "AKID".to_string(),
            secret_access_key: "SECRET".to_string(),
            endpoint: String::new(),
            remote_root: "sync-root".to_string(),
            profile: "default".to_string(),
            status: WebDavSyncStatus {
                last_error: Some("old error".to_string()),
                ..WebDavSyncStatus::default()
            },
        };

        let merged = merged_settings(
            Some(current),
            None,
            Some("new-bucket".to_string()),
            None,
            None,
            Some("https://s3.example.com".to_string()),
            None,
            None,
            true,
            false,
        );

        assert!(merged.enabled);
        assert!(!merged.auto_sync);
        assert_eq!(merged.region, "us-east-1");
        assert_eq!(merged.bucket, "new-bucket");
        assert_eq!(merged.secret_access_key, "SECRET");
        assert_eq!(merged.endpoint, "https://s3.example.com");
        assert_eq!(merged.status.last_error.as_deref(), Some("old error"));
    }
}
