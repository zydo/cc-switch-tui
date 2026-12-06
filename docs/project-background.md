# Project background

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/project-background.md) · [日本語](ja/project-background.md)

**CC-Switch TUI** is an independently maintained fork of [CC-Switch CLI](https://github.com/SaladDay/cc-switch-cli), starting from **v5.11.4** (`9a2bdf5a`). CC-Switch CLI is itself derived from the original [CC-Switch](https://github.com/farion1231/cc-switch) desktop project. This project is not an official release of either upstream.

## Why the name changed from CLI to TUI

Upstream already provides both a full-screen interactive TUI and scriptable CLI subcommands. **The rename does not introduce or reimplement a TUI, and it does not remove the CLI.** Both interfaces are inherited and retained.

The name `cc-switch-tui` primarily gives this independently maintained distribution its own repository, executable, package and configuration names, avoiding conflicts with upstream. It is not a claim that the upstream project lacks a TUI.

## Independent installation and state

The command is `cc-switch-tui`; its own data lives in `~/.cc-switch-tui/`, overridden only by `CC_SWITCH_TUI_CONFIG_DIR`. It does not automatically read or migrate `~/.cc-switch`, or fall back to `CC_SWITCH_CONFIG_DIR`. Daemon resources, default proxy ports (15821–15824), and the default remote sync root (`cc-switch-tui-sync`) are separate.

**The managed assistants' live configuration files can still be shared. Do not concurrently switch or take over the same assistant with both managers.** Explicit imports remain subject to data-format compatibility; separate storage is not automatic migration.

Releases include prebuilt binaries, installers, and Homebrew support. [Release](https://github.com/zydo/cc-switch-tui/releases/latest) · [Fork maintenance](FORK.md)

These guides track `main`; consult the release notes for features included in a published build.

**Changelog:** [CC-Switch TUI changes](../CHANGELOG.md) · [upstream history](https://github.com/SaladDay/cc-switch-cli/blob/v5.11.4/CHANGELOG.md)

## Upstream references

- [Fixed v5.11.4 starting tree](https://github.com/zydo/cc-switch-tui/tree/upstream-base/v5.11.4)
- [Original upstream changelog](https://github.com/SaladDay/cc-switch-cli/blob/v5.11.4/CHANGELOG.md)
- [Inherited engineering references](maintenance/README.md)
- [Historical TUI usability roadmap](tui-usability-roadmap.md)
- [Historical TUI performance observations](tui-blocking-performance-risks.md)

Legacy release notes and the copied changelog are not kept on this project's main
branch. The fixed archive branch preserves the original records and authorship.
Engineering references are not automatically adopted roadmaps; check current source
and project instructions before applying an old plan.
