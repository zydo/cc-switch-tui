# Provider, routing and proxy refactor plan

Branch `refactor/ir-hub`. Started 2026-12-09. This plan merges the provider/routing refactor planned on `main` (steps 0–5) with the proxy IR rewrite. The acceptance criteria for format conversion are in [ir-hub-acceptance.md](ir-hub-acceptance.md).

## Ground rules

- v0.x: no data migration and no backward compatibility. Old tables and settings may be wiped; the user re-adds providers.
- Big-bang rewrite: old and new code do not coexist, and the branch may stay broken between phases. Nothing is released until phase 6 passes.
- Data written by upstream cc-switch is never imported. Links and SQL backups are already refused (`a25fda37`).
- The co-installation goal still holds: this manager keeps its own state beside the upstream CLI and GUI and never writes theirs.
- Tests run only in `scripts/sandbox.sh`. Schema and live-config changes get an independent review (AGENTS.md).

## Target model

| Layer | Holds |
|---|---|
| Credential | An API key, or an OAuth kind with the apps allowed to use it. Claude OAuth stays Claude Code only. |
| Endpoint | One per wire format plus dialect (Anthropic Messages, OpenAI Chat, OpenAI Responses, Gemini; dialects xAI, Codex OAuth, Copilot, DeepSeek, Kimi, MiMo, OpenRouter, Zen, SiliconFlow, MiniMax, Antigravity…). A dialect declares its capabilities: reasoning control, `reasoning_content` replay, `cache_control`, non-leading system messages, accepted fields. |
| Provider | One global pool, shown in every app. Credential, endpoints, default models, `quota_source`. |
| AppBinding | Per-app overrides: model mapping, failover queue, app options. |
| ResolvedRoute | `resolve(app, provider, binding)` gives Direct, Routed (a node path through the hub) or Unavailable. It is the only thing the proxy reads, and it carries the provider scope that `reasoning_scope.rs` passes through a task-local today. |
| Conversion hub | Formats and dialects are nodes, conversions are paired edges (request, reply, stream). The fixed path is client dialect → client format → IR → upstream format → upstream dialect. The IR is modelled on Open Responses with vendor-prefixed extensions and is skipped when the formats match. |
| Usage and quota | Token usage is parsed by the wire format of the body, not the app. Balance and quota come from the provider's `quota_source` (subscription OAuth, vendor balance, coding plan, script, none) with one result model for time windows, prepaid balance and plan credits. |

## Phases

### 0. Baseline (done)

- Route matrix over every app and upstream format, plus a coverage baseline of 76.61% lines.
- Reasoning envelopes are bound to the serving provider; Antigravity effort reaches Anthropic.
- Upstream cc-switch import is removed.
- Acceptance inventory with decisions D-1 to D-7.
- `tests/ir_cases`: 158 cases, 7 marked pending.

### 1. Domain types

- `WireFormat`, `Dialect` with its capability set, `Credential`, `Endpoint`, `Provider`, `AppBinding`, `QuotaSource`, plus the provider templates that preset dialect capabilities and quota sources. Templates replace model-name and base-URL sniffing (`supports_reasoning_effort`, `reasoning_content` replay, vendor detection for R7/R8, balance URLs).
- Pure types and unit tests, no persistence.

### 2. Conversion hub

- IR types: check the Open Responses fields, then fix the core field list and the rule for promoting an extension field into the core. Review this with the user before writing codecs.
- One codec per format (Anthropic, Chat, Responses, Gemini), each with a round-trip property test.
- Dialect edges and node capabilities, client edges (Claude Code, Codex, Antigravity), transport hooks (auth, headers, stream-only aggregation).
- Stateful edges: the Gemini shadow store (D-2: full parts on both paths), the Codex→Chat history store, and a new signed-thinking store keyed by tool-call id for Chat clients routed to Anthropic. That store closes the open gap where Antigravity tool loops lose thinking.
- The 7 pending cases are fixed here.

### 3. Routing and proxy wiring

- The routing registry builds `ResolvedRoute`. The forwarder and handlers depend only on it. The provider scope moves into it, and the task-local and middleware in `reasoning_scope.rs` go away.
- Failover across providers of the same format: drop native reasoning tokens that belong to the previous provider (open gap from phase 0). The thinking rectifiers stay only on same-format passthrough (D-7).
- Delete the pairwise converters and `provider_routing.rs`.
- Recommended order: first build `ResolvedRoute` from the current stored providers through a temporary resolver. Then `ir_cases`, the route matrix and `tests/proxy_*.rs` check the hub before the schema changes, and a failure can only come from the hub. The temporary resolver is deleted in phase 4. It converts no formats, so it does not count as coexisting code.

### 4. Schema and services

- New tables for credentials, providers, endpoints, app bindings and quota; the old provider tables are dropped. Independent review before merging.
- Services: switching, failover per binding, and the live-config writers for each app, generated from the pool and the binding instead of an app-shaped `settings_config`.
- The usage parser is keyed by wire format. The quota sources (`subscription.rs`, `balance.rs`, `coding_plan.rs`, `usage_script.rs`) share one result model.
- Deep-link and SQL export formats follow the new schema. The legacy v1 config error path and other migration leftovers are removed.
- `tests/route_matrix/spec.rs` is the one test file that changes, as designed.

Design (decided at the start of phase 4):

- Tables: `pool_providers` (one row per `domain::Provider`, credential and quota as JSON columns), `pool_endpoints` (one row per endpoint, ordered) and `app_bindings` (app, provider, models, failover position, current flag, app settings). The old `providers` and `provider_endpoints` tables are dropped without migration.
- Each app has a projection in `src/pool/`: `extract` reads the shared fields (credential, endpoint, models) from the paths the app's settings use, `inject` writes them back to the same paths, and `template` builds settings for a provider the app has never stored. The binding keeps the app's last saved settings; a projection is that copy with the pool's current fields injected, so one edit of a key or URL reaches every app, and `inject(extract(x)) == x` is tested per app.
- The provider DAO keeps its per-app API (`get_all_providers(app)`, `save_provider(app, …)`, `set_current_provider`), implemented over the pool. Live-config writers, the TUI forms and the proxy keep consuming the per-app view until phase 5 adds pool-level screens.
- Revised during phase 4: an app lists only the providers bound to it. Listing every usable pool provider in every app made each whole-config save delete or rewrite other apps' providers. `get_unbound_providers(app)` and `bind_provider(app, pool_id)` offer the rest of the pool, which phase 5 shows. A binding maps the app's provider id to a pool id (`app_bindings.pool_id`). Apps that happen to use the same id (default imports, live-keyed OpenCode/Hermes/OpenClaw entries) get separate pool providers; sharing is always an explicit bind. Deleting removes the app's binding, and the pool provider goes with its last one.
- A projection carries a fingerprint of each pool field it was built from (`meta.poolBase`). The whole-config persist (`save_provider_changes`) stores only the fields a copy changed, so another app's untouched copy cannot undo an edit. Direct saves, migration and rollback snapshots are authoritative.
- The temporary resolver (`proxy/hub/legacy.rs`) and `provider_routing.rs` give way to `domain::resolve` over the pool provider.

### 5. TUI and CLI

- One provider pool visible in every app, per-app binding overrides, credential management, dialect and capability editing for custom providers, and quota display.
- User docs in English with zh-CN and ja translations.

### 6. Sweep, acceptance and release

- Dead code, stale names and documentation drift across the repository.
- Full acceptance: the full suite, the route matrix, `ir_cases` with no pending cases, and `tests/proxy_*.rs`. Coverage at least the phase 0 baseline.
- A real end-to-end run of each app in the macOS test guest, then release. For macOS release slices, check `--version` on the arm64 slice.

## Progress log

Kept current so work can resume from here.

- Phase 1: `src-tauri/src/domain/` holds the types and `resolve`. Provider templates move to the new types in phase 4, when the presets are rewritten against the new schema.
- Phase 2: `src-tauri/src/proxy/hub/` holds the IR, one codec per format, the stream converter, envelopes and tool naming. `tests/ir_cases` has no pending cases. `hub/round_trip.rs` checks every corpus request and reply for a one-pass fixed point (replies also keep their IR); encoding a request normalises it for the upstream, so request IR is checked by the corpus instead.
- Phase 3: every conversion goes through the hub (`2f15c8e0`); the pairwise converters are gone (`c866bc69`). `hub::legacy::route` is the temporary resolver over the stored providers, and the route carries the provider scope (`hub/scope.rs`, no task-local). Same-format failover drops native reasoning another provider produced (`proxy/reasoning_owner.rs`). `provider_routing.rs` reads the old provider shape, so it goes with the temporary resolver in phase 4.
- Phase 4 storage: schema v28 (`2f9014bf`, review fixes in `46e53c6e`) holds `pool_providers`, `pool_endpoints` and `app_bindings`; provider health and failover snapshots reference the binding. Cloud sync refuses snapshots from before v28. `domain::resolve` decides direct or proxied access (subscriptions are native to their own app; full URLs need the proxy for Claude Code and Codex; Antigravity's OpenAI gateway takes a bare or `/v1` base) and `pool::routing_requirement` replaced `provider_routing.rs`. `hub::resolve` (formerly `hub::legacy`) takes dialect and capabilities from the pool endpoint; the second review's fixes are in `c9d412f3` (failover queue lists app ids; copies take fresh fingerprints after a save; endpoints are fingerprinted per format).
- Phase 4 services (4d): usage is parsed by the client's wire format and every quota source reports a `UsageResult` (`3d88ba62`). The v1 config gate and the universal-provider DAO are gone, and the route matrix also sends each upstream body in small chunks (`c4cc9a8a`). Dialects (`734496f0`): an endpoint's dialect is the credential's, else the one chosen for the provider (`meta.dialect`, set by every builtin preset), else `Dialect::infer` from the host. Model and provider names are no longer read; saved Codex Chat reasoning settings still override the dialect's capabilities. Deep links go through `ProviderService::add` and SQL export dumps the tables as they are, so both follow v28 without changes.
- Phase 5 (`aa7f4d04`, review fixes in `ebbf13cc`): `provider pool list|unbound|bind` and `provider dialect`; in the TUI provider list `b` adds a provider from the pool and `D` picks a dialect. An edit to a provider several apps use refreshes the other apps' copies and live configs (`services/provider/pool.rs`), and after a persist an in-memory copy whose pool changed takes the stored copy. Endpoints record whether their dialect was chosen (`dialect_chosen`). The only model-name check left is `domain::reasoning_vendor_model`, used by the two repairs that restore DeepSeek/Kimi/MiMo reasoning behind a Standard gateway. Live-config read-backs during a switch update the pool but do not rewrite other apps' live configs until those apps next switch or sync. User docs (en, zh-CN, ja) cover the pool, dialects, quota and the empty pool after the schema 28 upgrade.
- Phase 6: lint warnings introduced by this branch are fixed (the rest predate it); architecture docs describe the pool and the hub; `ir_cases` has no pending cases. Coverage (sandbox `cargo llvm-cov`): 61,712 uncovered lines against 61,715 at the phase 0 baseline, so the branch leaves no more code untested; the ratio is 76.13% against 76.61% because about 5,600 lines of the old pairwise transforms (about 95% covered) were deleted. Cross-format property tests (`proxy/hub/round_trip.rs`), codec edge cases (`proxy/hub/edges.rs`) and the pool CLI and TUI pickers carry the new code.
