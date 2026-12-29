# 配置、备份与同步

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../configuration.md) · 简体中文 · [日本語](../ja/configuration.md)

本指南对应 `main` 分支；最新发行版包含的功能请参阅[发布说明](https://github.com/zydo/cc-switch-tui/releases/latest)。

<a id="configuration-management"></a>

## 配置管理

管理配置文件的备份、导入和导出。

**功能：** 自定义备份命名、交互式备份选择、自动轮换（保留 10 个）、导入/导出、通用配置片段、WebDAV 和 S3 兼容存储同步。

```bash
cc-switch-tui config show                # Display configuration
cc-switch-tui config path                # Show config file paths
cc-switch-tui config validate            # Validate config file

# Claude: open the TUI, edit a provider, then open its JSON editor
cc-switch-tui --app claude
# Read a legacy common snippet to copy into the configuration editor if needed
cc-switch-tui --app claude config common show

# Codex / Gemini still support common snippets
cc-switch-tui --app codex config common set --snippet 'model_reasoning_effort = "high"'
cc-switch-tui --app codex config common clear

# Backup
cc-switch-tui config backup              # Create backup (auto-named)
cc-switch-tui config backup --name my-backup  # Create backup with custom name

# Restore
cc-switch-tui config restore             # Interactive: select from backup list
cc-switch-tui config restore --backup <id>    # Restore specific backup by ID
cc-switch-tui config restore --file <path>    # Restore from external file

# Import/Export
cc-switch-tui config export <path>       # Export to external file
cc-switch-tui config import <path>       # Import from external file

cc-switch-tui config reset               # Reset to default configuration
```

请选择一种同步方式。运行 `config s3 set --help` 可查看存储桶、区域、凭据和自定义端点选项。下列命令供单独选用，请勿依次执行。

**下载前请备份本地数据库和技能目录。** `webdav download` 和 `s3 download` 均会立即应用远端快照，替换参与同步的数据库记录和本地技能文件，不会再次要求确认。上传则将本地快照写入远端。

导入、恢复或下载前，请先停止本地代理并关闭应用接管。如果警告提示恢复已提交，请先检查提示中提到的步骤再重试。数据库中可能已经写入恢复的数据。

**上传前请更新共用同一同步配置的所有设备。** 新版为每个快照单独保存文件，最后写入 `manifest.json`。本版仍能下载使用固定文件名的旧快照，但旧版客户端可能无法读取新快照。旧快照和中断上传的文件会保留在服务器上，并可能增加存储空间占用。

```bash
# WebDAV sync
cc-switch-tui config webdav show
cc-switch-tui config webdav set --base-url <url> --username <user> --password <password> --enable
cc-switch-tui config webdav jianguoyun --username <user> --password <password>
cc-switch-tui config webdav check-connection
cc-switch-tui config webdav upload
cc-switch-tui config webdav download
cc-switch-tui config webdav migrate-v1-to-v2

# S3-compatible sync
cc-switch-tui config s3 show
cc-switch-tui config s3 set --help
cc-switch-tui config s3 check-connection
cc-switch-tui config s3 upload
cc-switch-tui config s3 download
```

状态模型和配置文件位置见[架构与存储](architecture.md)。
