# Troubleshooting and FAQ

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/troubleshooting.md) · [日本語](ja/troubleshooting.md)

This guide tracks `main`; see the [release notes](https://github.com/zydo/cc-switch-tui/releases/latest) for features available in the latest release.

<details>
<summary><b>Why doesn't my configuration take effect after switching providers?</b></summary>

<br>

First, make sure the target CLI has been initialized at least once (i.e. its config directory exists). CC-Switch TUI may skip live sync for uninitialized apps; you will see a warning. Run the target CLI once (e.g. `claude --help`, `codex --help`, `gemini --help`, `opencode --help`, `openclaw --help`) or create `~/.hermes` for Hermes, then switch again.

This is usually caused by **environment variable conflicts**. If you have API keys set in system environment variables (like `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`), they will override CC-Switch TUI's configuration.

**Solution:**

1. Check for conflicts:
   ```bash
   cc-switch-tui env check --app claude
   ```

2. List all related environment variables:
   ```bash
   cc-switch-tui env list --app claude
   ```

3. If conflicts are found, manually remove them:
   - **macOS/Linux**: Edit your shell config file (`~/.bashrc`, `~/.zshrc`, etc.)
     ```bash
     # Find and delete the line with the environment variable
     nano ~/.zshrc
     # Or use your preferred text editor: vim, code, etc.
     ```
   - **Windows**: Open System Properties → Environment Variables and delete the conflicting variables

4. Restart your terminal for changes to take effect.

</details>

<details>
<summary><b>Proxy startup fails with `Address already in use`. What should I do?</b></summary>

<br>

This means another process is already listening on the proxy port. A common case after upgrading or debugging is that an old `cc-switch-tui daemon` / `cc-switch-tui proxy serve` process is still running in the background, but the new process did not attach to it.

First check the current proxy port with `cc-switch-tui proxy show`, for example `configured 15822`.

**macOS / Linux:**

```bash
# See which process owns the port. Replace 15822 with your proxy port.
lsof -nP -iTCP:15822 -sTCP:LISTEN

# List cc-switch-tui processes and identify the daemon / proxy worker.
ps -axo pid,ppid,stat,command | grep '[c]c-switch'

# If the daemon is reachable, stop it cleanly first.
cc-switch-tui daemon stop

# If the daemon is not reachable but the port is still occupied, terminate the matching PIDs.
kill <worker-pid> <daemon-pid>

# If they still do not exit, force terminate them.
kill -9 <worker-pid> <daemon-pid>
```

Only terminate processes that are clearly shown as `cc-switch-tui daemon start` or `cc-switch-tui proxy serve`. Do not kill unrelated apps just because they use a nearby port.

**Windows:**

```powershell
netstat -ano | findstr :15822
taskkill /PID <pid> /F
```

Then restart:

```bash
cc-switch-tui proxy show
cc-switch-tui
```

</details>

<details>
<summary><b>Which apps are supported?</b></summary>

<br>

CC-Switch TUI currently supports nine AI coding assistants:
- **Claude Code** (`--app claude`, default)
- **Codex** (`--app codex`)
- **Antigravity** (`--app agy`)
- **Gemini** (`--app gemini`)
- **Grok Build** (`--app grokbuild`)
- **OpenCode** (`--app opencode`)
- **Hermes** (`--app hermes`)
- **OpenClaw** (`--app openclaw`)
- **Pi** (`--app pi`)

Use the global `--app` flag to specify which app to manage:
```bash
cc-switch-tui --app codex provider list
```

</details>

<details>
<summary><b>How do I report bugs or request features?</b></summary>

<br>

Please open an issue on our [GitHub Issues](https://github.com/zydo/cc-switch-tui/issues) page with:
- Detailed description of the problem or feature request
- Steps to reproduce (for bugs)
- Your system information (OS, version)
- Relevant logs or error messages

</details>

### Antigravity

For Antigravity, install the native `agy` CLI and use `auth agy login` or explicitly import an existing login with `auth agy import-current`. Restart native clients after account switching. Official Quota requires native login and displays **used** percentages, while agy `/usage` displays remaining percentages. Refresh it with `r` on the provider row; the background query does not switch accounts. See [accounts and quota](accounts.md#antigravity-official-accounts).
