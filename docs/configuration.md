# Configuration, backups, and sync

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/configuration.md) · [日本語](ja/configuration.md)

This guide tracks `main`; see the [release notes](https://github.com/zydo/cc-switch-tui/releases/latest) for features available in the latest release.

## Configuration Management

Manage configuration backups, imports, and exports.

**Features:** Custom backup naming, interactive backup selection, automatic rotation (keep 10), import/export, common snippets, WebDAV and S3-compatible sync.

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

Choose one backend. Use `config s3 set --help` for bucket, region, credentials and custom endpoint options. The commands below are alternatives, so run only the operation you intend.

**Before downloading**, back up your local database and skills directory. Both `webdav download` and `s3 download` apply the remote snapshot immediately, replacing synced database records and local skill files without a confirmation prompt. An upload writes the local snapshot to the remote store.

Stop the local proxy and disable app takeovers before importing, restoring or downloading. If a warning says the restore was committed, check the named step before retrying. The database may already contain the restored data.

**Update every device that shares a sync profile before uploading.** New uploads give each snapshot its own files and publish `manifest.json` last. This version can still download snapshots that use fixed filenames. Older clients cannot reliably read new snapshots. Earlier and interrupted uploads retain data on the server and can increase storage use.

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

See [architecture and storage](architecture.md) for the state model and configuration file locations.
