//! Exact counters exported by agy; absent models remain unknown (never use today's provider).
//! Amounts are the matching Gemini API prices, like every other session-log import.
use super::{
    session_usage::{metadata_modified_nanos, SessionSyncResult},
    sql_helpers::INPUT_TOKEN_SEMANTICS_FRESH,
};
use crate::proxy::usage::calculator::{CostCalculator, ModelPricing};
use crate::proxy::usage::parser::TokenUsage;
use crate::{
    database::{lock_conn, Database},
    error::AppError,
    session_manager::providers::agy::{self, model_from_settings_change},
};
use rusqlite::{params, OptionalExtension};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod native_models;

struct AgySyncCursorUpdate<'a> {
    key: &'a str,
    modified: i64,
    size: i64,
    native_state: &'a str,
}

pub(crate) fn sync_agy_usage(db: &Database) -> Result<SessionSyncResult, AppError> {
    sync_agy_usage_with_cursors(db, &load_sync_cursors(db)?)
}

fn sync_agy_usage_with_cursors(
    db: &Database,
    cursors: &SyncCursors,
) -> Result<SessionSyncResult, AppError> {
    let mut files = agy::transcript_files();
    // Prefer the transcript and its companion database when both exist.
    let mut seen: HashSet<_> = files.iter().map(|(session, _)| session.clone()).collect();
    files.extend(
        agy::native_usage_files()
            .into_iter()
            .filter(|(session, _)| seen.insert(session.clone())),
    );
    sync_agy_usage_from_files_with_cursors(db, files, cursors)
}

#[cfg(test)]
fn sync_agy_usage_from_files(
    db: &Database,
    files: Vec<(String, PathBuf)>,
) -> Result<SessionSyncResult, AppError> {
    sync_agy_usage_from_files_with_cursors(db, files, &load_sync_cursors(db)?)
}

fn sync_agy_usage_from_files_with_cursors(
    db: &Database,
    files: Vec<(String, PathBuf)>,
    cursors: &SyncCursors,
) -> Result<SessionSyncResult, AppError> {
    let mut result = SessionSyncResult::default();
    if files.is_empty() {
        return Ok(result);
    }
    for (session_id, path) in files {
        result.files_scanned += 1;
        let cursor_key = format!("agy:{}", path.to_string_lossy());
        let cursor = cursors.get(&cursor_key);
        let metadata = match std::fs::metadata(&path) {
            Ok(meta) => meta,
            Err(e) => {
                result.errors.push(format!(
                    "{}: {e}",
                    crate::t!(
                        "Cannot read Antigravity transcript",
                        "无法读取 Antigravity 会话文稿"
                    )
                ));
                continue;
            }
        };
        let modified = metadata_modified_nanos(&metadata);
        let size = metadata.len() as i64;
        // Revisit unchanged transcripts once to recover steps missing from their export.
        let native_state = native_models::native_state_fingerprint(&path);
        let parser_state = format!("v5:{native_state}");
        if cursor.is_some_and(|c| {
            c.last_modified == modified
                && c.last_byte_offset == Some(size)
                && c.parser_state.as_deref() == Some(parser_state.as_str())
        }) {
            continue;
        }
        let transcript = (path.extension().is_none_or(|ext| ext != "db")).then_some(path.as_path());
        let rows = match transcript.map(agy::records).transpose() {
            Ok(rows) => rows.unwrap_or_default(),
            Err(error) => {
                result.errors.push(error);
                continue;
            }
        };
        let exported = rows
            .iter()
            .filter_map(|row| row["step_index"].as_u64())
            .collect();
        let native = native_models::native_database_path(&path).and_then(|database| {
            database
                .map(|database| native_models::missing_usage(&database, &session_id, &exported))
                .transpose()
        });
        let (recovered, stable) = match native {
            Ok(recovered) if native_state == native_models::native_state_fingerprint(&path) => {
                (recovered.unwrap_or_default(), true)
            }
            Ok(_) => {
                result.deferred_files += 1;
                (Vec::new(), false)
            }
            Err(error) => {
                log::debug!("Antigravity {session_id}: cannot recover native usage: {error}");
                result.deferred_files += 1;
                (Vec::new(), false)
            }
        };
        let sync_cursor = stable.then_some(AgySyncCursorUpdate {
            key: &cursor_key,
            modified,
            size,
            native_state: &parser_state,
        });
        match import_records_with_cursor(
            db,
            &session_id,
            &rows,
            transcript,
            &recovered,
            sync_cursor,
        ) {
            Ok((imported, skipped)) => {
                result.imported += imported;
                result.skipped += skipped;
            }
            Err(e) => result.errors.push(format!("Antigravity {session_id}: {e}")),
        }
    }
    Ok(result)
}

/// agy 记下的是显示名（`Gemini 3.8 Flash (High)`）；换成 `agy models` 第一列那样的 ID
/// （`gemini-3.8-flash-high`）才能对上定价表，查价时档位后缀会被剥掉。已经是 ID 的原样返回。
fn model_id_of(display: &str) -> String {
    if !display.contains(' ') {
        return display.to_string();
    }
    display
        .to_ascii_lowercase()
        .replace(" (", "-")
        .replace(['(', ')'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
}

/// Multi-model modes, not evidence of the model used for an individual response.
/// Display name and native alias of the same mode map to the same planner.
fn orchestrator_mode(model: &str) -> Option<&'static str> {
    match model_id_of(model.trim()).to_ascii_lowercase().as_str() {
        "orchestrator-carbon" | "gemini-pro-orchestrator" => Some("carbon"),
        "orchestrator-argon"
        | "gemini-pro-orchestrator-argon"
        | "gemini-pro-orchestrator-g1-pro" => Some("argon"),
        "orchestrator-neon" | "gemini-pro-orchestrator-neon" => Some("neon"),
        _ => None,
    }
}

fn is_orchestrator(model: &str) -> bool {
    orchestrator_mode(model).is_some()
}

/// Per-step alias exported by Antigravity (`agy` CLI and Desktop 2.33+) on Orchestrator worker
/// generations (`MODEL_PLACEHOLDER_M669`). Unlike `orchestrator_mode`, this already identifies the
/// Hydrogen worker role even without `conversations/<id>.db`, while still preferring native
/// field-21 display/tier metadata when present.
fn is_orchestrator_worker(model: &str) -> bool {
    model_id_of(model.trim()).eq_ignore_ascii_case("gemini-flash-worker-agy")
}

/// Mode names, role aliases, and generic labels that do not name a concrete worker model/tier.
fn is_unresolved_worker_target(model: &str) -> bool {
    let id = model_id_of(model.trim());
    id.is_empty()
        || id.eq_ignore_ascii_case("unknown")
        || is_orchestrator(&id)
        || is_orchestrator_worker(&id)
        || id == "gemini-flash"
}

/// 五个金额（输入、输出、缓存读、缓存写、合计）；查不到价格的记 0。
fn costs(
    conn: &rusqlite::Connection,
    pricing_cache: &mut HashMap<String, Option<ModelPricing>>,
    model: &str,
    tokens: [i64; 4],
) -> [String; 5] {
    let [input, output, cache_read, cache_write] =
        tokens.map(|v| u32::try_from(v).unwrap_or(u32::MAX));
    let usage = TokenUsage {
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cache_read,
        cache_creation_tokens: cache_write,
        model: Some(model.to_string()),
        message_id: None,
    };
    let pricing = pricing_cache
        .entry(model.to_string())
        .or_insert_with(|| crate::services::usage_stats::find_model_pricing(conn, model));
    let Some(pricing) = pricing.as_ref() else {
        return std::array::from_fn(|_| "0".to_string());
    };
    // 会话日志里的输入不含缓存（行也标成 fresh）。不能按 app_type 算：agy 的代理行是含缓存的
    // 口径（`sql_helpers::CACHE_INCLUSIVE_APP_TYPES`），按它算会把缓存从输入里再扣一遍。
    let cost = CostCalculator::calculate(&usage, pricing, rust_decimal::Decimal::ONE);
    [
        cost.input_cost,
        cost.output_cost,
        cost.cache_read_cost,
        cost.cache_creation_cost,
        cost.total_cost,
    ]
    .map(|value| value.to_string())
}

#[cfg(test)]
fn import_records(
    db: &Database,
    session: &str,
    rows: &[Value],
    transcript: Option<&Path>,
) -> Result<(u32, u32), AppError> {
    import_records_with_cursor(db, session, rows, transcript, &[], None)
}

fn import_records_with_cursor(
    db: &Database,
    session: &str,
    rows: &[Value],
    transcript: Option<&Path>,
    recovered: &[native_models::RecoveredStep],
    sync_cursor: Option<AgySyncCursorUpdate<'_>>,
) -> Result<(u32, u32), AppError> {
    // step_index 顺序决定模型归属：先按顺序扫一遍切换事件，再给每个响应打上当时的模型。
    let mut ordered: Vec<&Value> = rows.iter().collect();
    ordered.sort_by_key(|row| row["step_index"].as_u64().unwrap_or(u64::MAX));
    let mut current_model: Option<String> = None;
    let mut model_by_step = std::collections::HashMap::<u64, String>::new();
    for row in &ordered {
        let Some(step) = row["step_index"].as_u64() else {
            continue;
        };
        if row["type"] == "USER_INPUT" {
            if let Some(model) = row["content"].as_str().and_then(model_from_settings_change) {
                current_model = Some(model);
            }
        } else if row["type"] == "PLANNER_RESPONSE" {
            if let Some(model) = &current_model {
                model_by_step.entry(step).or_insert_with(|| model.clone());
            }
        }
    }

    // 子代理通常没有 Model Selection；Orchestrator 的选择只代表模式，需逐次读取实际模型。
    // 耗时和首字也只在原生库里有（transcript 的时间戳只到秒、没有完成时间）。
    let mut timing_by_step = std::collections::HashMap::new();
    let mut native_model_by_step = HashMap::new();
    let mut native_ok = true;
    if let Some(transcript) = transcript {
        let (settled, pruned) = steps_with_timing(db, session, &ordered)?;
        let wanted: Vec<u64> = ordered
            .iter()
            .filter(|row| row["type"] == "PLANNER_RESPONSE" && row["status"] == "DONE")
            .filter_map(|row| {
                let step = row["step_index"].as_u64()?;
                let selected =
                    known_model(row).or_else(|| model_by_step.get(&step).map(String::as_str));
                // Pruned steps can never be updated again, so their model is moot.
                let needs_model = selected
                    .is_none_or(|m| is_orchestrator(m) || is_orchestrator_worker(m))
                    && !pruned.contains(&step);
                (needs_model || !settled.contains(&step)).then_some(step)
            })
            .collect();
        if !wanted.is_empty() {
            match native_models::generations_for_transcript(transcript, &wanted) {
                Ok(generations) => {
                    for (step, generation) in generations {
                        if let Some(model) = generation.model {
                            native_model_by_step.insert(step, model);
                        }
                        if let Some(timing) = generation.timing {
                            timing_by_step.insert(step, timing);
                        }
                    }
                }
                Err(error) => {
                    native_ok = false;
                    log::debug!("Antigravity {session}: cannot read native models: {error}");
                }
            }
        }
    }

    timing_by_step.extend(
        recovered
            .iter()
            .filter_map(|step| Some((step.index, step.generation.timing?))),
    );
    let exported = rows.iter().filter_map(|row| {
        if row["type"] != "PLANNER_RESPONSE" || row["status"] != "DONE" {
            return None;
        }
        let step = row["step_index"].as_u64()?;
        let tokens = [
            "input_tokens",
            "output_tokens",
            "cache_read_tokens",
            "cache_write_tokens",
        ]
        .map(|name| {
            row[name]
                .as_u64()
                .and_then(|v| i64::try_from(v).ok())
                .unwrap_or(0)
        });
        Some((
            step,
            tokens,
            known_model(row),
            agy::timestamp(row).unwrap_or(0) / 1000,
            false,
        ))
    });
    let native_only = recovered.iter().map(|step| {
        (
            step.index,
            step.tokens.map(|tokens| tokens as i64),
            step.generation.model.as_deref(),
            step.timestamp_ms / 1000,
            true,
        )
    });

    let mut conn = lock_conn!(db.conn);
    let tx = conn.transaction()?;
    let mut pricing_cache = HashMap::new();
    let (mut imported, mut skipped) = (0, 0);
    for (step, [input, output, cache, write], recorded_model, created_at, recovered_only) in
        exported.chain(native_only)
    {
        if input == 0 && output == 0 && cache == 0 && write == 0 {
            continue;
        }
        let id = format!("agy:{session}:{step}");
        // Persist a tombstone with the row so retention never imports pruned history again.
        let fresh = tx
            .prepare_cached("INSERT OR IGNORE INTO session_usage_dedup(data_source,request_id,semantic_id,has_entry_id) VALUES ('agy_session',?1,?1,1)")?
            .execute([&id])?;
        if fresh == 0 && recovered_only {
            // An exported record or an archived request may already own this ID.
            skipped += 1;
            continue;
        }
        // `model` 存 ID（对得上定价和其它应用的统计），`request_model` 留显示名。
        let display = recorded_model
            .map(str::to_string)
            .or_else(|| model_by_step.get(&step).cloned())
            .or_else(|| native_model_by_step.get(&step).cloned())
            .unwrap_or_else(|| "unknown".to_string());
        let native_worker_model = native_model_by_step
            .get(&step)
            .map(String::as_str)
            .filter(|model| !is_unresolved_worker_target(model));
        let worker_without_native =
            is_orchestrator_worker(&display) && native_worker_model.is_none();
        let actual = if is_orchestrator(&display) {
            native_model_by_step
                .get(&step)
                .map(String::as_str)
                .unwrap_or(&display)
        } else if is_orchestrator_worker(&display) {
            native_worker_model.unwrap_or("gemini-4-hydrogen")
        } else {
            &display
        };
        // 路由下选的推理强度变体（`gemini-3.5-flash@high`），agy 记的是带标记的 ID：`model`
        // 存去掉标记的（和代理记的、定价表对得上），`request_model` 留着标记，看得出选了哪档。
        let model = model_id_of(actual);
        let provider_id = "_agy_session";
        let model = model
            .split_once('@')
            .map_or(model.clone(), |(base, _)| base.to_string());
        // 原生库暂时不可读时，保留已恢复的模型；Token 仍按最新日志更新。
        let (model, display) = if (model == "unknown"
            || is_orchestrator(&model)
            || worker_without_native)
            && fresh == 0
        {
            let previous = tx
                .prepare_cached(
                    "SELECT model, COALESCE(request_model, model) FROM proxy_request_logs
                  WHERE request_id=?1 AND model!='unknown' AND data_source='agy_session'",
                )?
                .query_row([&id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .optional()?;
            match previous {
                Some((old_model, old_display)) if model == "unknown" => (old_model, old_display),
                Some((old_model, old_display))
                    if worker_without_native
                        && ((is_orchestrator_worker(&old_display)
                            && !is_unresolved_worker_target(&old_model))
                            || (is_orchestrator(&old_display)
                                && old_model.starts_with("gemini-4-hydrogen"))) =>
                {
                    (old_model, display)
                }
                Some((old_model, old_display))
                    if !worker_without_native
                        && !is_orchestrator(&old_model)
                        && !is_orchestrator_worker(&old_model)
                        && orchestrator_mode(&old_display) == orchestrator_mode(&display) =>
                {
                    (old_model, old_display)
                }
                _ => (model, display),
            }
        } else {
            (model, display)
        };
        let [input_cost, output_cost, cache_cost, write_cost, total_cost] = costs(
            &tx,
            &mut pricing_cache,
            &model,
            [input, output, cache, write],
        );
        let pricing_model = pricing_cache
            .get(&model)
            .and_then(Option::as_ref)
            .map(|_| model.as_str())
            .unwrap_or("");
        // 原生库记的是精确值；读不到时耗时记 0、首字记 NULL，和其它会话日志一样表示「没有计时」。
        let timing = timing_by_step.get(&step);
        let latency_ms = timing.map_or(0, |t| t.latency_ms);
        let first_token_ms = timing.map(|t| t.first_token_ms);
        if fresh == 0 {
            // A rewritten completed step may correct counters; update retained detail only.
            // If retention already removed it, its tombstone still forbids resurrection.
            // Timing is only ever filled in: an unreadable native database keeps what was stored.
            let changed = tx
                .prepare_cached("UPDATE proxy_request_logs SET model=?2,request_model=?7,pricing_model=?15,input_tokens=?3,output_tokens=?4,cache_read_tokens=?5,cache_creation_tokens=?6,input_cost_usd=?8,output_cost_usd=?9,cache_read_cost_usd=?10,cache_creation_cost_usd=?11,total_cost_usd=?12,latency_ms=CASE WHEN ?13>0 THEN ?13 ELSE latency_ms END,first_token_ms=COALESCE(?14,first_token_ms) WHERE request_id=?1 AND (model!=?2 OR request_model!=?7 OR COALESCE(pricing_model,'')!=?15 OR input_tokens!=?3 OR output_tokens!=?4 OR cache_read_tokens!=?5 OR cache_creation_tokens!=?6 OR total_cost_usd!=?12 OR (?13>0 AND latency_ms!=?13) OR (?14 IS NOT NULL AND first_token_ms IS NOT ?14)) AND data_source='agy_session'")?
                .execute(params![id,model,input,output,cache,write,display,input_cost,output_cost,cache_cost,write_cost,total_cost,latency_ms,first_token_ms,pricing_model])?;
            imported += changed as u32;
            skipped += u32::from(changed == 0);
            continue;
        }
        // Native agy was verified with a local mock: input excludes cache, output includes
        // thinking. Never subtract cache or add thinking a second time. Missing historical
        // models remain unknown and unpriced; never fall back to the active provider.
        // 路由模式下代理可能已经用同一个 ID 记了这一步（genai 请求，见 `proxy::providers::agy::
        // session_usage_id`）：以代理那份为准，这里不插；上面的 UPDATE 也只改会话导入的行。
        let inserted = tx.prepare_cached("INSERT OR IGNORE INTO proxy_request_logs (
            request_id,provider_id,app_type,model,request_model,input_tokens,output_tokens,
            cache_read_tokens,cache_creation_tokens,input_cost_usd,output_cost_usd,
            cache_read_cost_usd,cache_creation_cost_usd,total_cost_usd,latency_ms,first_token_ms,status_code,
            session_id,provider_type,is_streaming,cost_multiplier,created_at,data_source,input_token_semantics,pricing_model
        ) VALUES (?1,?18,'agy',?2,?10,?3,?4,?5,?6,?11,?12,?13,?14,?15,?16,?17,200,?7,'agy_session',1,'1',?8,'agy_session',?9,?19)")?
        .execute(params![id, model, input, output, cache, write, session, created_at, INPUT_TOKEN_SEMANTICS_FRESH, display, input_cost, output_cost, cache_cost, write_cost, total_cost, latency_ms, first_token_ms, provider_id, pricing_model])?;
        imported += inserted as u32;
        skipped += u32::from(inserted == 0);
    }
    if let Some(cursor) = sync_cursor {
        let native_stable = transcript.is_none_or(|path| {
            cursor.native_state == format!("v5:{}", native_models::native_state_fingerprint(path))
        });
        let parser_state = (native_ok && native_stable).then_some(cursor.native_state);
        tx.prepare_cached(
            "INSERT OR REPLACE INTO session_log_sync
                 (file_path, last_modified, last_line_offset, last_synced_at, last_byte_offset, parser_state)
             VALUES (?1, ?2, 0, unixepoch(), ?3, ?4)",
        )?
        .execute(params![
            cursor.key,
            cursor.modified,
            cursor.size,
            parser_state,
        ])?;
    }
    tx.commit()?;
    Ok((imported, skipped))
}

/// Steps that need nothing more from the native database for timing: imported with a
/// timing already, or imported and since pruned (the tombstone forbids re-importing them).
/// Also returns the pruned subset on its own. Keeps steady-state syncs from reopening
/// every conversation database.
fn steps_with_timing(
    db: &Database,
    session: &str,
    rows: &[&Value],
) -> Result<(HashSet<u64>, HashSet<u64>), AppError> {
    let conn = lock_conn!(db.conn);
    let mut query = conn.prepare(
        "SELECT EXISTS(SELECT 1 FROM session_usage_dedup
                       WHERE data_source='agy_session' AND request_id=?1),
                EXISTS(SELECT 1 FROM proxy_request_logs WHERE request_id=?1),
                EXISTS(SELECT 1 FROM proxy_request_logs
                       WHERE request_id=?1 AND latency_ms<=0)",
    )?;
    let (mut settled, mut pruned) = (HashSet::new(), HashSet::new());
    for step in rows
        .iter()
        .filter(|row| row["type"] == "PLANNER_RESPONSE" && row["status"] == "DONE")
        .filter_map(|row| row["step_index"].as_u64())
    {
        let (imported, detail, untimed) =
            query.query_row([format!("agy:{session}:{step}")], |r| {
                Ok((
                    r.get::<_, bool>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, bool>(2)?,
                ))
            })?;
        if imported && !untimed {
            settled.insert(step);
        }
        if imported && !detail {
            pruned.insert(step);
        }
    }
    Ok((settled, pruned))
}

fn known_model(row: &Value) -> Option<&str> {
    row["model"]
        .as_str()
        .filter(|model| !model.trim().is_empty() && !model.eq_ignore_ascii_case("unknown"))
}

#[derive(Default)]
struct SyncCursor {
    last_modified: i64,
    last_byte_offset: Option<i64>,
    parser_state: Option<String>,
}
type SyncCursors = HashMap<String, SyncCursor>;

fn load_sync_cursors(db: &Database) -> Result<SyncCursors, AppError> {
    let conn = lock_conn!(db.conn);
    let mut query = conn.prepare("SELECT file_path,last_modified,last_byte_offset,parser_state FROM session_log_sync WHERE file_path LIKE 'agy:%'")?;
    let rows = query.query_map([], |row| {
        Ok((
            row.get(0)?,
            SyncCursor {
                last_modified: row.get(1)?,
                last_byte_offset: row.get(2)?,
                parser_state: row.get(3)?,
            },
        ))
    })?;
    Ok(rows.collect::<Result<HashMap<_, _>, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn sync_agy_usage_recovers_completed_steps_missing_from_the_export() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let root = home.path().join(".gemini/antigravity-cli");
        let conversations = root.join("conversations");
        let logs = root.join("brain/partial/.system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::create_dir_all(&conversations).unwrap();
        let transcript = logs.join("transcript_full.jsonl");
        let exported = json!({
            "step_index": 1, "type": "PLANNER_RESPONSE", "status": "DONE",
            "input_tokens": 21, "output_tokens": 3
        });
        std::fs::write(&transcript, format!("{exported}\n")).unwrap();

        let native = native_models::write_test_database(
            &conversations.join("partial.db"),
            &[
                (1, 0, "gemini-4-argon"),
                (2, 1, "gemini-4-argon"),
                (3, 2, "gemini-4-argon"),
                (4, 3, "gemini-4-argon"),
                (5, 4, "gemini-4-argon"),
            ],
        );
        for (step, generation, status, origin) in [
            (1, 0, 3, ""),
            (2, 1, 3, ""),
            (3, 2, 2, ""),
            (4, 3, 3, "21b06a6b-4e97-41ba-8b29-84dbc4ee6880"),
            (5, 4, 3, ""),
        ] {
            native_models::set_test_step_usage(&native, step, generation, status, origin);
        }
        drop(native);
        let native_only = native_models::write_test_database(
            &conversations.join("native-only.db"),
            &[(1, 0, "gemini-4-argon")],
        );
        native_models::set_test_step_usage(&native_only, 1, 0, 3, "");
        drop(native_only);

        let db = Database::memory().unwrap();
        db.conn
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO session_usage_dedup (data_source,request_id,semantic_id,has_entry_id)
             VALUES ('agy_session','agy:partial:5','agy:partial:5',1)",
                [],
            )
            .unwrap();
        let sync = || {
            sync_agy_usage_from_files(
                &db,
                vec![
                    ("partial".into(), transcript.clone()),
                    ("native-only".into(), conversations.join("native-only.db")),
                ],
            )
        };
        let first = sync().unwrap();
        assert!(first.errors.is_empty(), "{:?}", first.errors);
        assert_eq!(
            (first.files_scanned, first.imported, first.skipped),
            (2, 3, 1)
        );
        assert_eq!(first.deferred_files, 0);
        let counts = |id: &str| -> (String, i64, i64, i64, i64) {
            db.conn.lock().unwrap().query_row(
                "SELECT model,input_tokens,output_tokens,cache_read_tokens,cache_creation_tokens
                 FROM proxy_request_logs WHERE request_id=?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            ).unwrap()
        };
        assert_eq!(counts("agy:partial:1").1, 21);
        let expected = ("gemini-4-argon".into(), 60, 7, 20, 8);
        assert_eq!(counts("agy:partial:2"), expected);
        assert_eq!(counts("agy:native-only:1"), expected);
        assert_eq!(sync().unwrap().imported, 0);

        let late = json!({
            "step_index": 2, "type": "PLANNER_RESPONSE", "status": "DONE",
            "input_tokens": 63, "output_tokens": 7
        });
        std::fs::write(&transcript, format!("{exported}\n{late}\n")).unwrap();
        assert_eq!(sync().unwrap().imported, 1);
        assert_eq!(counts("agy:partial:2").1, 63);
        assert_eq!(sync().unwrap().imported, 0);
        let total: i64 = db
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM proxy_request_logs", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(total, 3);
    }

    #[test]
    fn corrections_retention_proxy_identity_and_fresh_costs() {
        let db = Database::memory().unwrap();
        db.conn.lock().unwrap().execute("INSERT OR REPLACE INTO model_pricing(model_id,display_name,input_cost_per_million,output_cost_per_million,cache_read_cost_per_million,cache_creation_cost_per_million) VALUES ('agy-test','AGY Test','1','2','0.1','3')", []).unwrap();
        let mut rows = vec![
            json!({"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","model":"agy-test","input_tokens":100,"output_tokens":20,"cache_read_tokens":50,"cache_write_tokens":10}),
        ];
        assert_eq!(import_records(&db, "test", &rows, None).unwrap(), (1, 0));
        let state = || {
            db.conn.lock().unwrap().query_row("SELECT input_tokens,output_tokens,cache_read_tokens,input_token_semantics,total_cost_usd,pricing_model FROM proxy_request_logs WHERE request_id='agy:test:1'",[],|r| Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?))).unwrap()
        };
        assert_eq!(
            state(),
            (
                100,
                20,
                50,
                INPUT_TOKEN_SEMANTICS_FRESH,
                "0.000175".into(),
                "agy-test".into()
            )
        );
        assert_eq!(import_records(&db, "test", &rows, None).unwrap(), (0, 1));
        rows[0]["input_tokens"] = json!(120);
        assert_eq!(import_records(&db, "test", &rows, None).unwrap(), (1, 0));
        assert_eq!(state().0, 120);
        db.conn
            .lock()
            .unwrap()
            .execute("DELETE FROM proxy_request_logs", [])
            .unwrap();
        assert_eq!(import_records(&db, "test", &rows, None).unwrap(), (0, 1));
        db.conn.lock().unwrap().execute("INSERT INTO proxy_request_logs(request_id,provider_id,app_type,model,input_tokens,output_tokens,latency_ms,status_code,created_at,data_source) VALUES('agy:proxy:1','provider','agy','agy-test',170,20,5,200,1000,'proxy')",[]).unwrap();
        assert_eq!(import_records(&db, "proxy", &rows, None).unwrap(), (0, 1));
        assert_eq!(
            db.conn
                .lock()
                .unwrap()
                .query_row(
                    "SELECT input_tokens FROM proxy_request_logs WHERE request_id='agy:proxy:1'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            170
        );
    }

    #[test]
    fn proxy_replaces_earlier_session_without_resurrecting_it() {
        let db = Database::memory().unwrap();
        let rows = vec![
            json!({"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","input_tokens":120,"output_tokens":20,"cache_read_tokens":50}),
        ];
        assert_eq!(
            import_records(&db, "late-proxy", &rows, None).unwrap(),
            (1, 0)
        );
        // Same canonical identity and replacement policy used by the proxy writer.
        db.conn.lock().unwrap().execute("INSERT OR REPLACE INTO proxy_request_logs(request_id,provider_id,app_type,model,input_tokens,output_tokens,latency_ms,status_code,created_at,data_source) VALUES('agy:late-proxy:1','provider','agy','model',170,20,5,200,1000,'proxy')",[]).unwrap();
        assert_eq!(
            import_records(&db, "late-proxy", &rows, None).unwrap(),
            (0, 1)
        );
        let conn = db.conn.lock().unwrap();
        let (count, source, input): (i64, String, i64) = conn
            .query_row(
                "SELECT COUNT(*),data_source,input_tokens FROM proxy_request_logs",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((count, source.as_str(), input), (1, "proxy", 170));
    }

    #[test]
    fn cursor_read_failure_aborts_sync() {
        let db = Database::memory().unwrap();
        db.conn
            .lock()
            .unwrap()
            .execute_batch("DROP TABLE session_log_sync;")
            .unwrap();
        assert!(sync_agy_usage_from_files(&db, Vec::new()).is_err());
        assert_eq!(
            db.conn
                .lock()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM proxy_request_logs", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn row_failure_rolls_back_dedup_and_cursor() {
        let db = Database::memory().unwrap();
        db.conn.lock().unwrap().execute_batch("CREATE TRIGGER reject_agy BEFORE INSERT ON proxy_request_logs BEGIN SELECT RAISE(ABORT,'fixture failure'); END;").unwrap();
        let rows = vec![
            json!({"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","input_tokens":3}),
        ];
        assert!(import_records_with_cursor(
            &db,
            "rollback",
            &rows,
            None,
            &[],
            Some(AgySyncCursorUpdate {
                key: "agy:fixture",
                modified: 1,
                size: 2,
                native_state: "v5:none"
            })
        )
        .is_err());
        let conn = db.conn.lock().unwrap();
        for table in [
            "session_log_sync",
            "session_usage_dedup",
            "proxy_request_logs",
        ] {
            assert_eq!(
                conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
    }
}
