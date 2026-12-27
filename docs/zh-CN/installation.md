# 安装

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../installation.md) · 简体中文 · [日本語](../ja/installation.md)

本指南对应 `main` 分支；最新发行版包含的功能请参阅[发布说明](https://github.com/zydo/cc-switch-tui/releases/latest)。

发行版提供 macOS、Windows 和 Linux 预编译包。可使用下面的 Homebrew 或安装脚本，也可从[发布页面](https://github.com/zydo/cc-switch-tui/releases/latest)下载。

<a id="build-from-source"></a>

## 从源码构建

**前提条件：**
- Rust 1.91.1+（[通过 rustup 安装](https://rustup.rs/)）

**构建：**
```bash
git clone https://github.com/zydo/cc-switch-tui.git
cd cc-switch-tui/src-tauri
cargo build --release

# Binary location: ./target/release/cc-switch-tui
```

**安装到系统：**
```bash
# macOS/Linux
sudo cp target/release/cc-switch-tui /usr/local/bin/

# Windows
copy target\release\cc-switch-tui.exe C:\Windows\System32\
```

<a id="homebrew"></a>

## Homebrew

通过共享的 [zydo tap](https://github.com/zydo/homebrew-tap) 安装或升级稳定版。

```sh
brew install zydo/tap/cc-switch-tui
brew upgrade zydo/tap/cc-switch-tui
```

上游 `cc-switch-cli` 是另一个软件包，安装的命令是 `cc-switch`。
Homebrew 安装的版本应通过 Homebrew 更新，不使用内置自更新替换文件。

<a id="script-installers"></a>

## 脚本安装

macOS / Linux：

```sh
curl -fsSL https://github.com/zydo/cc-switch-tui/releases/latest/download/install.sh | bash
```

Windows PowerShell：

```powershell
irm https://github.com/zydo/cc-switch-tui/releases/latest/download/install.ps1 | iex
```

脚本在替换二进制前使用 `checksums.txt` 验证压缩包 SHA-256。
`CC_SWITCH_TUI_INSTALL_DIR` 修改安装目录；显式覆盖使用 `CC_SWITCH_TUI_FORCE=1`。
Unix 脚本支持 `CC_SWITCH_TUI_LINUX_LIBC=glibc`。固定版本时先下载脚本，再执行
`bash install.sh vX.Y.Z` 或 `pwsh -File install.ps1 -Version vX.Y.Z`。
首次下载依赖 HTTPS，校验和不能证明已被攻破的发布服务器可信；内置自更新还会验证 minisign 签名。

tag 发布需要通过 Rust 检查、包构建、安装器验收和签名验证。CI 使用 `lipo` 检查 macOS 通用包是否包含两种架构，并在 Intel 上测试安装器。
在隔离虚拟机中进行 Apple Silicon 原生测试是独立的可选步骤。
普通 main/PR 检查和手动演练只执行验证。详见[发布说明](../FORK.md)。
