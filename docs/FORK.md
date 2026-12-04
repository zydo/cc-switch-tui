# CC-Switch TUI maintenance

## Lineage and scope

This independent MIT-licensed distribution starts at CC-Switch CLI **v5.11.4**, commit
`9a2bdf5accd010d9f661370cf043dfe2828394b4`. Preserve the original copyright and license.
The original changelog and release notes remain in the fixed upstream-base archive
branch, not in this project's main-branch release documents. Upstream schema fixtures
retain their original attribution. None of these are this fork's release history or
current commercial relationships. Active presets do not carry upstream
referral URLs, paid-placement markers or newly generated affiliation flags.
Unmerged feature branches are not implicitly included in the fork foundation.

Local starting references:

- `upstream-base/v5.11.4`: fixed fork starting point; do not advance it.
- `main`: independent development. Do not rewrite published downstream history.

## Independent project identity

The upstream project already provides both the TUI and scriptable CLI. Renaming to
`cc-switch-tui` avoids repository, package, executable and configuration conflicts;
it does not introduce or reimplement a TUI. Both interfaces remain maintained.

Repository awards, popularity badges, sponsorships and referral arrangements from
upstream do not become claims or relationships of this fork. Third-party provider
support remains available without promotional treatment. Existing/imported records
retain their legacy metadata for compatibility; no automatic rewrite or deletion of
user-owned provider data is performed.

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
| Explicit-import deep-link scheme | `ccswitch-tui://` |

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

### Sequential handoff and shared files

Only one manager may actively control an assistant at a time; this includes its
background daemon/proxy workers, not just an open TUI or GUI window. Disable the
old manager's takeover before quitting it. Then explicitly select the provider
in the new manager before enabling its proxy. The fork uses a distinct reserved
proxy marker; generic upstream placeholders are not proof of ownership.
Read-only startup must not restore a private backup over a foreign/direct live
configuration. Shared client API keys are not silently copied into an existing
private provider merely when enabling takeover; edit/import credentials explicitly.

Managed zsh activation sources a fork-owned helper under
`~/.local/share/cc-switch-tui/shell/activate.zsh`. It does not put initialization
inside upstream activation blocks. Lifecycle changes invalidate only recognizable
generated `.zcompdump*` caches, not user shell configuration. Unsafe nested or
malformed markers left by pre-release builds are rejected without removing
content; move the foreign block outside the fork block before retrying.

The explicit import schemes do not imply OS URL-handler registration: bare-binary
installers do not register or replace upstream desktop handlers. Assistant-owned
variables such as `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and API/base-URL variables keep
their native meanings. Do not deliberately point the fork's configurable manager
root at an upstream manager's directory.

## Build and Homebrew

Use `cargo build --locked --release` under `src-tauri/`. Runtime validation on the
maintainer's Mac must stay inside isolated Linux Docker containers; native macOS
and Windows acceptance runs on disposable GitHub runners, never real user homes.

The formula generator and its tests live in the application repository under
`packaging/homebrew/`. Published stable releases update
[zydo/homebrew-tap](https://github.com/zydo/homebrew-tap) automatically.
Stable installs use signed, prebuilt release archives.

## CI and tag-triggered release

`CI` runs on main pushes, PRs and manual dispatches. It validates Rust code
and release tooling, and reports the protected `Required CI` check. It never
signs or publishes artifacts.

`Release validation` is a separate manual workflow that runs CI, benchmarks,
platform packaging and real installer acceptance. It produces unsigned test
artifacts without access to signing or tap credentials.

`Release` runs only on `v*` tag pushes. After checking the tag, it calls the same
release-validation workflow, then signs, publishes and updates Homebrew. Linux x64/ARM64 musl and
glibc, Windows x64 and macOS universal artifacts are produced. The macOS slices
are built on Intel runners and checked with `lipo`; Intel installer acceptance
runs in CI, with native Apple Silicon acceptance available in the isolated VM.
Each installation uses a new HOME and checks version, completions and rejection
of corrupt updates.

A newer commit cancels the same PR's superseded running workflow. Running main
and tag workflows are not cancelled; GitHub may still replace an older pending
run in the same concurrency group. Version updates and security updates have
separate Dependabot groups, reducing per-dependency security-update matrices.
Formatting does not restore an unused Cargo cache. Dependency caches are saved
only by main pushes or manual main runs. Release and benchmark builds also use a
pinned, content-addressed compiler cache; PR and tag runs read it without writing.
The compiler cache keys source/compiler inputs rather than relying on checkout
mtimes, and it does not replace any build, installer, signing or release gate.
Cache hits and misses are reported by the cache action; cold builds and hosted
runner queues can still dominate latency.

For a packaging rehearsal, run `Release validation` and choose the intended
branch. For ordinary branch checks, run `CI`; neither workflow has a release-mode
flag. Signing and publishing require a version tag through `Release`.
PR jobs never receive the signing key. A tag must exactly match the Cargo version,
point to an ancestor of main and have `docs/releases/<tag>.md` notes. Only after
all checks, all platform installations and signing succeed can that tag's run
publish a draft's verified assets. macOS updates use only the universal package
verified to contain both architectures. Thin intermediates remain build artifacts. Existing
public releases are not overwritten. Publication is serialized across version tags,
and only a greater stable semantic version may become latest.
Pre-release tags publish as pre-releases, not as the latest stable version.

The release includes all archives, LICENSE inside each package, `install.sh`,
`install.ps1`, `checksums.txt`, detached minisign signatures and `latest.json`.
Installer hashes detect corruption over HTTPS; built-in updates additionally
verify the embedded public key. `CC_SWITCH_TUI_RELEASES_URL` permits HTTPS mirrors
or a loopback HTTP test server; it must only point to a trusted release source.

The approved `CC_SWITCH_TUI_MINISIGN_SECRET_KEY` Actions secret signs releases and
is checked against `src-tauri/updater/minisign.pub`. Its local ignored copy in
`.release-keys/` must remain mode 0600 inside a mode-0700 directory and be backed up
securely. Never track or log it. Do not rotate it after users install without a
key-transition plan.

For each release, validate the intended main
commit and push its matching version tag. The `upstream-base/v5.11.4` branch
preserves the original fork point.

After stable publication, the release workflow verifies the public release ID,
tag commit and checksum signature, generates the formula from trusted source,
and pushes only `Formula/cc-switch-tui.rb` to tap main with its dedicated deploy
key. An identical formula is a no-op. Older releases cannot replace a newer
formula, and concurrent tap changes are fetched and retried without force.
The deploy key is permitted to update main directly; tap CI runs on its push.
The tap administrator exemption supports this release credential.

Dependabot checks Actions and compatible Cargo.lock updates weekly in grouped PRs.
Only genuine Dependabot PRs limited to immutable action pins (same positions,
identities, structure and modes) or the app Cargo.lock can receive dependency-scope
approval and be queued for native GitHub auto-merge. Scope approval may precede CI;
it is not a CI-success attestation. GitHub's protected-branch rules are the sole
merge-readiness authority, not a client-side reconstruction of CI timing. Dependabot PRs remain subject to protected aggregate checks and review requirements. Cargo manifests, ordinary PRs and Grok Build changes are not eligible.
Release display titles use `CC Switch TUI v<version>`, separate from the Git tag.
