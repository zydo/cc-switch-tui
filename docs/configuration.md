# Configuration, backups, and sync

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/configuration.md) · [日本語](ja/configuration.md)

This guide tracks `main`; see the [release notes](https://github.com/zydo/cc-switch-tui/releases/latest) for features available in the latest release.

## Configuration Management

Manage configuration backups, imports, and exports.

**Features:** Custom backup naming, interactive backup selection, automatic rotation (keep 10), import/export, common snippets, WebDAV sync.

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

# WebDAV sync
cc-switch-tui config webdav show
cc-switch-tui config webdav set --base-url <url> --username <user> --password <password> --enable
cc-switch-tui config webdav jianguoyun --username <user> --password <password>
cc-switch-tui config webdav check-connection
cc-switch-tui config webdav upload
cc-switch-tui config webdav download
cc-switch-tui config webdav migrate-v1-to-v2

cc-switch-tui config reset               # Reset to default configuration
```

See [architecture and storage](architecture.md) for the state model and configuration file locations.
