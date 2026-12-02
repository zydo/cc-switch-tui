# CC-Switch TUI maintenance

## Lineage and scope

This independent MIT-licensed distribution starts at CC-Switch CLI **v5.11.4**, commit
`9a2bdf5accd010d9f661370cf043dfe2828394b4`. Preserve the original copyright and license.
Historical changelogs, release notes, third-party affiliate URLs and upstream schema
fixtures retain their original attribution. They are not this fork's release history.
The first fork version is **0.1.0**. Unmerged feature branches, including Grok Build
support, are not implicitly included in the fork foundation.

Local starting references:

- `upstream-base/v5.11.4`: fixed fork starting point; do not advance it.
- `main`: independent development. Do not rewrite published downstream history.

## Isolation contract

| Resource | Fork identity |
| --- | --- |
| Command and Cargo package | `cc-switch-tui` |
| Data root | `~/.cc-switch-tui` |
| Root override | `CC_SWITCH_TUI_CONFIG_DIR` only |
| SQLite file | `cc-switch-tui.db` |
| Daemon runtime directory | `$XDG_RUNTIME_DIR/cc-switch-tui` |
| Daemon state/log directory | `$XDG_STATE_HOME/cc-switch-tui`, or `~/.local/state/cc-switch-tui` |
| Runtime environment variables | `CC_SWITCH_TUI_*` |
| Default proxy ports | Claude 15821; Codex 15822; Gemini 15823; other apps 15824 |
| Default remote sync root | `cc-switch-tui-sync` |
| Registered deep-link scheme | `ccswitch-tui://` |

The daemon retains its existing private-directory fallback when XDG paths are unset.
Old `CC_SWITCH_*` variables are not aliases. No automatic import, database copy or
migration from `~/.cc-switch` is performed. The Rust library name `cc_switch_lib`
and existing database/data protocol versions and the shared SQL magic header are intentionally retained to avoid
unnecessary internal or schema changes. Explicit `ccswitch://` resource imports
remain accepted; the fork does not register itself as that scheme's OS handler.

These guarantees separate the manager, not the applications it manages. Both editions
can still write the same assistant's settings, credentials, prompts and skills.
Do not concurrently switch or proxy-take-over the same assistant with both editions.
Manually choosing an upstream directory, remote sync root, or proxy port overrides
isolation deliberately. Explicit import/restore still requires format compatibility;
sharing a schema version is not a promise that every newer upstream snapshot works.

## Local build and Homebrew

From this checkout:

```sh
cd src-tauri
cargo build --locked --release
# target/release/cc-switch-tui
```

`Formula/cc-switch-tui.rb` is initially **HEAD-only**: it does not invent a release URL
or checksum before a release exists. After the independent repository is published,
use the source repository itself as an explicitly named tap:

```sh
brew tap zydo/tui https://github.com/zydo/cc-switch-tui.git
brew install --HEAD zydo/tui/cc-switch-tui
brew upgrade --fetch-HEAD zydo/tui/cc-switch-tui
```

The explicit Git URL lets `zydo/tui` use the source repository's `Formula/` directory;
it does not require a separately named `homebrew-tui` repository. The formula fetches
the published fork's main, not uncommitted local changes. Current Homebrew does not
load arbitrary local Ruby formula paths through `brew install`, so use the tap-qualified
name above. A separate tap repository can be introduced later if desired. After the
first release, add its immutable source URL and verified SHA-256 to the formula for
stable installs. No `cc-switch` executable or completion alias is installed.
Homebrew installations must update through Homebrew, not self-replacement.

## Release signing and remote setup

The fork must use its own updater signing key. The tracked public key is
`src-tauri/updater/minisign.pub`. Private signing material must never be tracked,
printed in logs, included in archives, or copied into documentation.

For the initial local setup, private material may be kept in the ignored
`.release-keys/` directory with directory mode 0700 and file mode 0600. Back it up
securely outside this checkout before removing or relocating the checkout. It is
not application state and is never installed with the binary.

Before publishing:

1. Create or rename the independent GitHub repository to `zydo/cc-switch-tui` and
   intentionally configure the desired git remotes. Nothing in this change creates,
   renames, pushes to, or changes settings on a remote repository.
2. Configure its `CC_SWITCH_TUI_MINISIGN_SECRET_KEY` Actions secret with the fork's
   signing key. For unattended signing, use an unencrypted minisign key protected by
   GitHub Secrets, or adapt the workflow for an independently protected password.
   GitHub fork settings/secrets are not inherited automatically.
3. Build and validate only with isolated app/home directories. On the maintainer's
   Mac, runtime tests belong in an isolated Linux container, not the real home.
4. Ensure the Cargo version, release tag and `docs/releases/<tag>.md` agree. The
   release workflow rejects inherited tags whose version differs from the fork.
5. Publish only deliberately: the workflow packages `cc-switch-tui` binaries, signs
   them with the fork key, verifies signatures against its public key and generates
   a manifest using the current GitHub repository. The installer and updater target
   the independent repository and never fall back to upstream releases.
6. Verify release downloads and checksums. The published source repository also
   serves the explicit `zydo/tui` tap; update its formula as appropriate. Public install URLs are not usable until the fork release actually exists.

Do not rotate the public key after users install without an explicit updater-key
transition plan. Do not push all inherited upstream tags as new fork releases.
