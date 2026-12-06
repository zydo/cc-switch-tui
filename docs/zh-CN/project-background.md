# 项目背景

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../project-background.md) · 简体中文 · [日本語](../ja/project-background.md)

**CC-Switch TUI** 是 [CC-Switch CLI](https://github.com/SaladDay/cc-switch-cli) 的独立维护分支，分叉起点为 **v5.11.4**（`9a2bdf5a`）。CC-Switch CLI 本身又源自最初的 [CC-Switch](https://github.com/farion1231/cc-switch) 桌面项目。本项目不是这两个上游项目的官方发行版。

<a id="why-the-name-changed-from-cli-to-tui"></a>

## 为什么从 CLI 改名为 TUI

上游已经同时提供全屏交互式 TUI 和可脚本化的 CLI 子命令。**本次改名不代表新增或重新实现 TUI，也不意味着移除 CLI。** 两种界面都继承自上游，并继续保留。

选择 `cc-switch-tui`，主要是为了给独立维护和发布的分支提供不同的仓库、命令、软件包及配置命名，避免与上游发生命名冲突，而不是强调上游缺少 TUI。

<a id="independent-installation-and-state"></a>

## 独立安装与数据目录

命令为 `cc-switch-tui`，自身数据默认存放在 `~/.cc-switch-tui/`，仅通过 `CC_SWITCH_TUI_CONFIG_DIR` 覆盖。不会自动读取或迁移 `~/.cc-switch`，也不会回退使用 `CC_SWITCH_CONFIG_DIR`。daemon 运行资源、默认代理端口（15821–15824）及默认远端同步根目录（`cc-switch-tui-sync`）均独立。

**两版仍可能修改同一套编码工具的实际配置文件，不要同时对同一个工具执行切换或代理接管。** 显式导入仍需满足数据格式兼容要求；独立存储不等于自动迁移。

发行版提供预编译包、安装脚本和 Homebrew 支持。[正式发布](https://github.com/zydo/cc-switch-tui/releases/latest) · [分叉维护说明](../FORK.md)

这些指南对应 `main` 分支；已发布版本包含的功能请参阅发布说明。

**更新日志：** [CC-Switch TUI 的改动](../../CHANGELOG.md) · [上游历史](https://github.com/SaladDay/cc-switch-cli/blob/v5.11.4/CHANGELOG.md)

<a id="upstream-references"></a>

## 上游参考资料

- [固定的 v5.11.4 起始版本](https://github.com/zydo/cc-switch-tui/tree/upstream-base/v5.11.4)
- [原始上游更新日志](https://github.com/SaladDay/cc-switch-cli/blob/v5.11.4/CHANGELOG.md)
- [继承的工程参考资料](../maintenance/README.md)
- [历史 TUI 可用性路线图](../tui-usability-roadmap.md)
- [历史 TUI 性能观察](../tui-blocking-performance-risks.md)

本项目主分支不保留旧的上游发布说明和复制的更新日志。固定归档分支保留原始记录与作者归属。
工程参考资料不会自动成为本项目的路线图；采用旧计划前，请核对当前源码和项目指引。
