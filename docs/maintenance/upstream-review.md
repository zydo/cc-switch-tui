# CC-Switch CLI upstream review

The checkpoint records **reviewed history**. It does not imply a merge or a port.
Carry forward open items when advancing the checkpoint. Keep upstream attribution
and the original license for any material subsequently imported.

## Checkpoint · 2026-12-26

- Source: [SaladDay/cc-switch-cli](https://github.com/SaladDay/cc-switch-cli), branch `main`.
- Reviewed through [v5.13.0](https://github.com/SaladDay/cc-switch-cli/commit/b8b326f82f80bff6196b5dc602be054244c9d26f), inclusive.
- Fork point: `9a2bdf5accd010d9f661370cf043dfe2828394b4` (v5.11.4).
- Compared with TUI `1fb33d969de0c8b49b39a9464d4c4d23cc2e6947` on main, including the badge changes after v0.1.5.
- Scope: all 40 upstream commits since the fork point. Static comparison only. The priorities below are recommendations, with no measured speedups or runtime reproductions implied.

## Next review

Run from the repository root. Check that `origin` still points to SaladDay.
The fetch updates only the remote-tracking ref. If the ancestry check fails,
investigate the divergence before choosing a new range.

```bash
git remote get-url origin
reviewed=b8b326f82f80bff6196b5dc602be054244c9d26f
git fetch --no-tags origin refs/heads/main:refs/remotes/origin/main &&
  git merge-base --is-ancestor "$reviewed" origin/main &&
  git log --reverse --format='%h %ad %s' --date=short "$reviewed"..origin/main
```

Inspect each candidate with `git show` and compare its current callers, storage
layout and tests on TUI main. Record the new full SHA above and in the command
only after reviewing the range. Revisit open items even when the range is empty.

## First candidates

The first three items were selected for a separate change after v0.1.5.
Their evidence describes the comparison commit above. Exercise the new regression
cases in the sandbox before considering runtime verification complete. Explicit
reasoning effort and the performance work remain open.

| Upstream | Local evidence and proposed acceptance check |
| --- | --- |
| [#602](https://github.com/SaladDay/cc-switch-cli/pull/602) · `bf7d1490` | **OpenCode history.** [The reader](../../src-tauri/src/session_manager/providers/opencode.rs) selects V2 by row presence, uses the migration timestamp without checking completion, and does not load `session_part`. Reuse the focused fixtures for interrupted migrations, newer V1 continuations and V2 assistant parts stored by ordinal. Check listing, detail and [paged transcripts](../../src-tauri/src/session_manager/transcript.rs) against the same fixture. Leave the upstream database migrations out. |
| [#608](https://github.com/SaladDay/cc-switch-cli/pull/608) · `6d8de89f` | **Failed restores.** [SkillsBackup::restore](../../src-tauri/src/services/webdav_sync/archive.rs) consumes the temporary directory. A failed rollback copy can drop the recovery copy when the guard goes out of scope. Retain it on rollback failure and report the recovery path. Separately test executable permission round trips for regular files, preserving the fork's existing path, link and size checks. Test both WebDAV and S3 through the shared restore path. |
| [#608](https://github.com/SaladDay/cc-switch-cli/pull/608) · `6d8de89f` | **Model discovery.** [The parser](../../src-tauri/src/services/provider/models.rs) accepts `data[].id` and `models[].name`. Add fixtures for `models[].slug`, `models[].id`, empty identifiers and the `models/` prefix. Keep the current OpenAI response precedence. This can ship independently of sync changes. |
| [#586](https://github.com/SaladDay/cc-switch-cli/pull/586) · `e7c43dc6` | **Explicit reasoning effort.** [The IR reader](../../src-tauri/src/proxy/hub/reasoning.rs) immediately maps explicit Anthropic `max` to `xhigh`. Preserve the distinction through the IR and decide at the destination using verified endpoint capabilities. Test capable and incompatible destinations, adaptive thinking, and failover in the route matrix. Avoid reintroducing model-name routing. |

## Performance work to measure

- [#603](https://github.com/SaladDay/cc-switch-cli/pull/603) · `a7e186a7`. Both [SSE readers](../../src-tauri/src/proxy/sse.rs) and the [IR decoder](../../src-tauri/src/proxy/hub/events.rs) drain the front for each event. Benchmark a single chunk with thousands of short events, then try consuming by offset and compacting once. Preserve split UTF-8, CRLF and trailing incomplete events.
- [#614](https://github.com/SaladDay/cc-switch-cli/pull/614) · `7bba1082` and [#618](https://github.com/SaladDay/cc-switch-cli/pull/618) · `a4ad1d2f`. [Startup](../../src-tauri/src/main.rs) drops the recovered state and [provider commands](../../src-tauri/src/cli/commands/provider.rs) open another. Measure `provider list` first. Reuse startup state where safe, keeping recovery order, daemon exclusions and the fork's pool conflict checks. Evaluate batched persistence separately.
- [#615](https://github.com/SaladDay/cc-switch-cli/pull/615) · `ab11a410`. [Metadata scans](../../src-tauri/src/session_manager/providers/utils.rs) read two windows of up to 256 KiB per file. Try the 32 KiB probe with bounded fallback. Compare bytes read and metadata on small, large and oversized-line fixtures.
- [#616](https://github.com/SaladDay/cc-switch-cli/pull/616) · `ff1ea85e` and [#619](https://github.com/SaladDay/cc-switch-cli/pull/619) · `2541f901`. Profile [startup cost backfill](../../src-tauri/src/database/mod.rs), repeated usage queries and per-file sync-state reads. Test warm and cold imports, rotated files, pricing edits and identical totals before batching Codex, Gemini and Pi reads.
- [#617](https://github.com/SaladDay/cc-switch-cli/pull/617) · `37b40efd`. Profile [TUI reloads](../../src-tauri/src/cli/tui/data.rs) after MCP, skill and OpenClaw edits. Reuse unaffected snapshots only if stale background results cannot overwrite a more recent edit.

## Other decisions

| Upstream commits | Decision |
| --- | --- |
| `0c88cea0` (#580), `0456fa80` (#626) | Consider Windows temporary Claude/Codex launches and isolated `start agy` as separate features. Test cleanup, cancellation, native argument conflicts and credential isolation before exposing either. |
| `85a348bd`, `26e34f5a`, `4de502f1`, `2e65a2ef` (#623–625, #628) | TUI has its own Antigravity projection, routes and session importer. Borrow regression cases selectively. Keep exact [session and step identity](../../src-tauri/src/proxy/providers/agy.rs) and [retention tests](../../src-tauri/src/services/session_usage_agy.rs) ahead of heuristic usage matching. |
| `7ab9dcb4`, `11faef91`, `a0c8aab9`, `57cb01e0` (#582, #593, #606, #607) | Reuse isolated-home fixtures and small counterexamples as Rust regressions. Keep the sandbox requirement. Defer a separate solver dependency. |
| `766322a2`, `267d3fe6`, `c1d1e237`, `91b3d9f9`, `826a5f31` | Already covered by the PowerShell installer, OpenCode Go inference URL recognition, newer Codex client version, Claude temporary-launch cleanup and pinned toolchain docs. Copilot reasoning from #608 is also covered by `c8c4ec7a`. |
| `c81e88ec`, `bc8dfab9`, `7e6b0bf2` | Skip desktop schema compatibility and non-GitHub repository reconciliation. The fork removed upstream snapshot imports and uses its own pool schema. Revisit host identity if multi-host skills are added. |
| `f75921db`, `c6b1ec7d`, `3c247a3a` | Keep local agent instructions, review procedure, translations and sandbox. Reuse individual invariants where applicable. |
| `d6c2e633`, `d522902d`, `6a052673`, `af28161e`, `fbe0629b`, `4c10bccf`, `73160cc5`, `3e85e9a2`, `b8b326f8` | Skip sponsor, relay and independent upstream release changes. |
