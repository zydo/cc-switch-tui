//! Native Antigravity session discovery and CLI conversation deletion.
use super::utils::{extract_text, parse_timestamp_to_ms, truncate_summary};
use crate::session_manager::{
    cache, scan_cache_store::ScanCacheStore, SearchSnippet, SessionMessage, SessionMessageBatch,
    SessionMessageBatchBuilder, SessionMeta, SessionSearchHit,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{BufRead, BufReader, Read},
    ops::ControlFlow,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, SystemTime},
};

fn resume_command(profile: Option<&Path>, id: &str) -> String {
    let prefix = profile
        .map(|p| {
            format!(
                " --gemini_dir={}",
                crate::session_manager::terminal::shell_escape(&p.to_string_lossy())
            )
        })
        .unwrap_or_default();
    format!("agy{prefix} --conversation={id}")
}
/// Antigravity CLI keeps sessions in `~/.gemini/antigravity-cli/brain`, while the desktop app
/// writes the same layout to `~/.gemini/antigravity/brain`, the standalone IDE writes to
/// `~/.gemini/antigravity-ide/brain`, and standalone ACP runs write to
/// `~/.gemini/antigravity-acp/brain`. API-key providers run agy with a private `--gemini_dir`
/// (`~/.cc-switch-tui/agy/<provider>/`), so their sessions live under that directory's
/// `antigravity-cli/brain`. T3 Code runs `antigravity-acp` with an isolated `GEMINI_HOME` per
/// instance (`~/.t3/userdata/providers/antigravity/<instance>/antigravity-acp/brain`, or under
/// `$T3CODE_HOME`). All of them are scanned.
pub fn session_roots() -> Vec<PathBuf> {
    session_sources()
        .into_iter()
        .map(|source| source.root)
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ResumeMode {
    /// Default CLI conversation resumed with `agy --conversation=<id>`.
    Default,
    /// CC Switch API-key private profile resumed with `agy --gemini_dir=<dir> --conversation=<id>`.
    PrivateProfile(PathBuf),
    /// Desktop app (`antigravity`), standalone IDE (`antigravity-ide`), or external ACP-managed
    /// conversation (standalone `antigravity-acp` or T3 Code) that cannot be resumed via
    /// `agy --conversation`.
    Unsupported,
}

impl ResumeMode {
    fn command(&self, conversation_id: &str) -> Option<String> {
        match self {
            Self::Default => Some(resume_command(None, conversation_id)),
            Self::PrivateProfile(dir) => Some(resume_command(Some(dir.as_path()), conversation_id)),
            Self::Unsupported => None,
        }
    }
}

/// One Antigravity `brain` root together with how its sessions can be resumed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionSource {
    root: PathBuf,
    resume: ResumeMode,
}

fn non_empty_env_path(key: &str) -> Option<PathBuf> {
    let raw = std::env::var_os(key)?;
    match raw.to_str() {
        Some(text) => {
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
        }
        None => (!raw.is_empty()).then(|| PathBuf::from(raw)),
    }
}

fn t3_code_homes() -> Vec<PathBuf> {
    // Avoid leaking an ambient T3CODE_HOME into tests that isolate home via CC_SWITCH_TUI_TEST_HOME.
    let env_home = if non_empty_env_path("CC_SWITCH_TUI_TEST_HOME").is_some() {
        None
    } else {
        non_empty_env_path("T3CODE_HOME")
    };
    collect_t3_code_homes(&crate::config::get_home_dir(), env_home)
}

fn collect_t3_code_homes(home_dir: &Path, env_home: Option<PathBuf>) -> Vec<PathBuf> {
    let mut homes = Vec::new();
    let mut seen_canonical = HashSet::new();
    for candidate in env_home
        .into_iter()
        .chain(std::iter::once(home_dir.join(".t3")))
    {
        if homes.contains(&candidate) {
            continue;
        }
        if let Ok(canonical) = candidate.canonicalize() {
            if !seen_canonical.insert(canonical) {
                continue;
            }
        }
        homes.push(candidate);
    }
    homes
}

fn sorted_subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .map(|entry| entry.path())
        .collect();
    dirs.sort();
    dirs
}

/// Each scanned `brain` root with its resume mode.
fn session_sources() -> Vec<SessionSource> {
    session_sources_for(
        crate::agy_config::gemini_dir().join("antigravity-cli"),
        &crate::config::get_app_config_dir().join("agy"),
        &t3_code_homes(),
    )
}

fn session_sources_for(
    cli: PathBuf,
    key_profiles_root: &Path,
    t3_homes: &[PathBuf],
) -> Vec<SessionSource> {
    let desktop = cli.with_file_name("antigravity");
    let ide = cli.with_file_name("antigravity-ide");
    let acp = cli.with_file_name("antigravity-acp");
    let mut sources = vec![
        SessionSource {
            root: cli.join("brain"),
            resume: ResumeMode::Default,
        },
        SessionSource {
            root: desktop.join("brain"),
            resume: ResumeMode::Unsupported,
        },
        SessionSource {
            root: ide.join("brain"),
            resume: ResumeMode::Unsupported,
        },
        SessionSource {
            root: acp.join("brain"),
            resume: ResumeMode::Unsupported,
        },
    ];
    for dir in sorted_subdirs(key_profiles_root) {
        sources.push(SessionSource {
            root: dir.join("antigravity-cli").join("brain"),
            resume: ResumeMode::PrivateProfile(dir),
        });
    }
    for t3_home in t3_homes {
        for state_dir in ["userdata", "dev"] {
            let instances_root = t3_home
                .join(state_dir)
                .join("providers")
                .join("antigravity");
            for instance_dir in sorted_subdirs(&instances_root) {
                sources.push(SessionSource {
                    root: instance_dir.join("antigravity-acp").join("brain"),
                    resume: ResumeMode::Unsupported,
                });
            }
        }
    }
    sources
}

#[allow(dead_code)]
pub fn scan_sessions() -> Vec<SessionMeta> {
    scan_roots(&session_sources(), &|| false).unwrap_or_default()
}

/// Every readable `transcript_full.jsonl` across CLI, IDE, ACP, T3 Code, and API-key roots,
/// including `/btw` side questions and `/boost` subagent runs that [`scan_sessions`] hides from
/// the session list.
pub(crate) fn transcript_files() -> Vec<(String, PathBuf)> {
    transcript_files_in_roots(&session_roots())
}

/// Session usage can survive in a conversation database after the transcript is absent.
pub(crate) fn native_usage_files() -> Vec<(String, PathBuf)> {
    let mut files = Vec::new();
    for root in session_roots() {
        if !safe_path(&root) {
            continue;
        }
        let Some(base) = root.parent().and_then(|base| base.canonicalize().ok()) else {
            continue;
        };
        let conversations = base.join("conversations");
        for entry in fs::read_dir(&conversations).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "db") {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|id| id.to_str())
                .filter(|id| valid_session_id(id))
            else {
                continue;
            };
            if let Some(path) = db_file(&conversations, Some(&base), id) {
                files.push((id.to_owned(), path));
            }
        }
    }
    files
}

pub(crate) fn transcript_files_in_roots(roots: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for root in roots {
        let canonical_root = root.canonicalize().ok();
        for (id, path) in transcript_files_in_root(root, canonical_root.as_deref()) {
            if seen.insert(id.clone()) {
                files.push((id, path));
            }
        }
    }
    files
}

fn transcript_files_in_root(root: &Path, canonical_root: Option<&Path>) -> Vec<(String, PathBuf)> {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| {
            let id = entry
                .file_name()
                .into_string()
                .ok()
                .filter(|id| valid_session_id(id))?;
            Some((id.clone(), valid_transcript(root, canonical_root, &id)?))
        })
        .collect()
}

fn valid_transcript(root: &Path, canonical_root: Option<&Path>, id: &str) -> Option<PathBuf> {
    let path = root
        .join(id)
        .join(".system_generated/logs/transcript_full.jsonl");
    (safe_path(&path)
        && path.is_file()
        && path
            .canonicalize()
            .ok()
            .zip(canonical_root)
            .is_some_and(|(path, root)| path.starts_with(root)))
    .then_some(path)
}

/// Missing roots are tolerated; a session id found in several roots is reported once. The first
/// root wins, except that an index-only entry yields to a later root holding the transcript: the
/// IDE can continue a conversation the CLI index also lists, and only the transcript has usage.
fn scan_roots(
    sources: &[SessionSource],
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<SessionMeta>, cache::StreamScanStop> {
    let mut seen = HashMap::new();
    let mut sessions: Vec<SessionMeta> = Vec::new();
    for source in sources {
        if cancelled() {
            return Err(cache::StreamScanStop::Cancelled);
        }
        for meta in scan_root(&source.root, &source.resume, cancelled) {
            if cancelled() {
                return Err(cache::StreamScanStop::Cancelled);
            }
            match seen.get(&meta.session_id) {
                None => {
                    seen.insert(meta.session_id.clone(), sessions.len());
                    sessions.push(meta);
                }
                // Replace the whole entry so its resume command matches the transcript's root.
                Some(&i) if sessions[i].source_path.is_none() && meta.source_path.is_some() => {
                    sessions[i] = meta;
                }
                Some(_) => {}
            }
        }
    }
    if cancelled() {
        return Err(cache::StreamScanStop::Cancelled);
    }
    Ok(sessions)
}

fn valid_session_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn scan_root(
    root: &Path,
    resume: &ResumeMode,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Vec<SessionMeta> {
    if !safe_path(root) {
        return Vec::new();
    }
    let base = root.parent().unwrap_or(root);
    let conv_dir = base.join("conversations");
    let canonical_root = root.canonicalize().ok();
    let canonical_base = base.canonicalize().ok();
    let mut seen_dbs = HashSet::new();
    let mut index = read_summaries(
        root,
        base,
        canonical_root.as_deref(),
        canonical_base.as_deref(),
        resume,
        &mut seen_dbs,
        cancelled,
    );
    let mut sessions = Vec::new();
    for (id, path) in transcript_files_in_root(root, canonical_root.as_deref()) {
        if cancelled() {
            break;
        }
        if index.subagents.contains(&id) {
            continue;
        }
        let summary = index.sessions.remove(&id);
        // Side questions (/btw) and unindexed internal runs are never written to
        // conversation_summaries.db when the index database is present.
        if summary.is_none()
            && (index.has_db
                || db_file(&conv_dir, canonical_base.as_deref(), &id).is_some_and(|db_path| {
                    seen_dbs.insert(db_path.clone());
                    is_non_main_trajectory(&db_path)
                }))
        {
            continue;
        }
        let has_summary = summary.is_some();
        let mut meta = summary.unwrap_or_else(|| SessionMeta {
            provider_id: "agy".into(),
            session_id: id.clone(),
            title: None,
            summary: None,
            project_dir: None,
            created_at: None,
            last_active_at: None,
            source_path: None,
            resume_command: resume.command(&id),
            ..SessionMeta::default()
        });
        let mut has_user_input = false;
        // Avoid parsing every transcript on list refresh when agy's own index is complete.
        if meta.title.is_none() || meta.last_active_at.is_none() {
            if let Ok(rows) = indexed_records(&path, cancelled)
                .map(|rows| rows.into_iter().map(|(_, _, _, v)| v).collect::<Vec<_>>())
            {
                has_user_input = rows.iter().any(|v| v["type"] == "USER_INPUT");
                let first = first_prompt(&rows);
                if meta.title.is_none() {
                    meta.title = first.map(|s| truncate_summary(s, 80));
                }
                if meta.summary.is_none() {
                    meta.summary = first.map(|s| truncate_summary(s, 160));
                }
                if meta.created_at.is_none() {
                    meta.created_at = rows.iter().find_map(timestamp);
                }
                if meta.last_active_at.is_none() {
                    meta.last_active_at = rows.iter().filter_map(timestamp).max();
                }
            }
        }
        if meta.title.is_none() {
            if !has_summary && !has_user_input {
                continue;
            }
            meta.title = Some(fallback_session_title(meta.project_dir.as_deref(), &id));
        }
        meta.source_path = Some(path.to_string_lossy().into_owned());
        sessions.push(meta);
    }
    // A binary-only conversation can still be found and resumed, but has no readable transcript.
    for mut meta in index.sessions.into_values() {
        if meta.title.is_none() {
            meta.title = Some(fallback_session_title(
                meta.project_dir.as_deref(),
                &meta.session_id,
            ));
        }
        sessions.push(meta);
    }
    if let Some(conv_prefix) = canonical_conv_dir(&conv_dir, canonical_base.as_deref()) {
        let keep_existing_files = !index.has_db && base.join("conversation_summaries.db").exists();
        prune_trajectory_cache(&conv_prefix, &seen_dbs, keep_existing_files);
    }
    sessions
}

fn fallback_session_title(project_dir: Option<&str>, session_id: &str) -> String {
    project_dir
        .and_then(|p| Path::new(p).file_name())
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(session_id)
        .to_string()
}

fn first_prompt(rows: &[Value]) -> Option<&str> {
    rows.iter()
        .filter(|v| v["type"] == "USER_INPUT")
        .filter_map(|v| v["content"].as_str())
        .map(user_request)
        .map(str::trim)
        .find(|s| !s.is_empty())
}

#[derive(Default)]
struct SummaryIndex {
    has_db: bool,
    sessions: BTreeMap<String, SessionMeta>,
    subagents: HashSet<String>,
}

fn wal_sibling_path(path: &Path) -> PathBuf {
    let mut wal = path.as_os_str().to_os_string();
    wal.push("-wal");
    PathBuf::from(wal)
}

fn has_nonempty_wal(path: &Path) -> bool {
    let wal_nonempty = |db: &Path| match fs::metadata(wal_sibling_path(db)) {
        Ok(meta) => meta.len() > 0,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => true,
    };
    if wal_nonempty(path) {
        return true;
    }
    path.canonicalize()
        .ok()
        .filter(|canonical| canonical != path)
        .is_some_and(|canonical| wal_nonempty(&canonical))
}

pub(crate) fn open_db(path: &Path) -> Option<rusqlite::Connection> {
    if !safe_path(path)
        || !safe_path(&wal_sibling_path(path))
        || !safe_path(&path.with_extension("db-shm"))
    {
        return None;
    }
    let flags =
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    match rusqlite::Connection::open_with_flags(path, flags) {
        Ok(conn) => {
            let _ = conn.busy_timeout(Duration::ZERO);
            let probe = conn.prepare("SELECT 1 FROM sqlite_master LIMIT 1").err();
            match probe {
                None => return Some(conn),
                Some(rusqlite::Error::SqliteFailure(err, _))
                    if err.code == rusqlite::ErrorCode::CannotOpen => {}
                Some(_) => return None,
            }
        }
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.code == rusqlite::ErrorCode::CannotOpen && path.is_file() => {}
        Err(_) => return None,
    }
    open_db_immutable(path, flags)
}

/// Fallback for checkpointed WAL databases without a `-shm` sibling that fail in
/// `SQLITE_OPEN_READ_ONLY` with `SQLITE_CANTOPEN` (14). Refuses to open when a non-empty `-wal`
/// file exists, because `immutable=1` would silently ignore uncheckpointed rows in `-wal`.
fn open_db_immutable(path: &Path, flags: rusqlite::OpenFlags) -> Option<rusqlite::Connection> {
    if has_nonempty_wal(path) {
        return None;
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    let mut uri = url::Url::from_file_path(&abs).ok()?;
    uri.set_query(Some("immutable=1"));
    let conn = rusqlite::Connection::open_with_flags(
        uri.as_str(),
        flags | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .ok()?;
    conn.busy_timeout(Duration::ZERO).ok()?;
    conn.prepare("SELECT 1 FROM sqlite_master LIMIT 1").ok()?;
    Some(conn)
}

fn canonical_conv_dir(conv_dir: &Path, canonical_base: Option<&Path>) -> Option<PathBuf> {
    conv_dir
        .canonicalize()
        .ok()
        .or_else(|| canonical_base.map(|base| base.join("conversations")))
}

fn trajectory_cache_key(path: &Path) -> PathBuf {
    if let Ok(canonical) = path.canonicalize() {
        return canonical;
    }
    let mut missing = Vec::new();
    let mut cur = path;
    while let (Some(parent), Some(name)) = (cur.parent(), cur.file_name()) {
        missing.push(name.to_os_string());
        if let Ok(mut canonical) = parent.canonicalize() {
            for component in missing.into_iter().rev() {
                canonical.push(component);
            }
            return canonical;
        }
        cur = parent;
    }
    path.to_path_buf()
}

fn prune_trajectory_cache(
    conv_prefix: &Path,
    seen_dbs: &HashSet<PathBuf>,
    keep_existing_files: bool,
) {
    if !keep_existing_files {
        TRAJECTORY_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|path, _| !path.starts_with(conv_prefix) || seen_dbs.contains(path));
        return;
    }
    let candidates: Vec<PathBuf> = TRAJECTORY_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .keys()
        .filter(|path| path.starts_with(conv_prefix) && !seen_dbs.contains(*path))
        .cloned()
        .collect();
    let missing: HashSet<PathBuf> = candidates
        .into_iter()
        .filter(|path| !path.is_file())
        .collect();
    if !missing.is_empty() {
        TRAJECTORY_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|path, _| !missing.contains(path));
    }
}

/// Returns the canonicalized path of `conversations/<id>.db` when it exists inside `canonical_base`.
/// Returning the canonical path keeps `TRAJECTORY_CACHE` keys aligned with `delete_session`.
fn db_file(conv_dir: &Path, canonical_base: Option<&Path>, id: &str) -> Option<PathBuf> {
    let path = conv_dir.join(format!("{id}.db"));
    if !safe_path(&path) || !path.is_file() {
        return None;
    }
    let canonical = path.canonicalize().ok()?;
    canonical_base
        .is_none_or(|base| canonical.starts_with(base))
        .then_some(canonical)
}

const SIDE_QUESTION_TRAJECTORY_TYPE: i64 = 22;

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    modified: SystemTime,
    len: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DbStamp {
    db: FileStamp,
    wal: Option<FileStamp>,
}

fn db_stamp(db_path: &Path) -> Option<DbStamp> {
    let db_meta = fs::metadata(db_path).ok()?;
    let db = FileStamp {
        modified: db_meta.modified().ok()?,
        len: db_meta.len(),
    };
    let wal = match fs::metadata(wal_sibling_path(db_path)) {
        Ok(meta) => Some(FileStamp {
            modified: meta.modified().ok()?,
            len: meta.len(),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    Some(DbStamp { db, wal })
}

static TRAJECTORY_CACHE: LazyLock<Mutex<HashMap<PathBuf, (DbStamp, bool)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Side questions (`/btw`) use `trajectory_meta.trajectory_type = 22` (`SIDE_QUESTION`) and are
/// excluded. Results are cached by canonical path + `.db`/`-wal` stamp so list refreshes do not
/// reopen every database while still noticing uncheckpointed WAL updates.
fn is_non_main_trajectory(canonical_db_path: &Path) -> bool {
    let stamp = db_stamp(canonical_db_path);
    if let Some(stamp) = stamp {
        if let Some(&(cached_stamp, non_main)) = TRAJECTORY_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(canonical_db_path)
        {
            if cached_stamp == stamp {
                return non_main;
            }
        }
    }
    let Some(conn) = open_db(canonical_db_path) else {
        return false;
    };
    let result = conn.query_row(
        "SELECT trajectory_type FROM trajectory_meta LIMIT 1",
        [],
        |r| r.get::<_, Option<i64>>(0),
    );
    let non_main = match result {
        Ok(t) => t == Some(SIDE_QUESTION_TRAJECTORY_TYPE),
        Err(rusqlite::Error::QueryReturnedNoRows) => false,
        Err(rusqlite::Error::SqliteFailure(err, Some(ref msg)))
            if err.code == rusqlite::ErrorCode::Unknown && msg.contains("no such") =>
        {
            false
        }
        Err(_) => return false,
    };
    if let Some(stamp) = stamp {
        TRAJECTORY_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(canonical_db_path.to_path_buf(), (stamp, non_main));
    }
    non_main
}

fn read_summaries(
    root: &Path,
    base: &Path,
    canonical_root: Option<&Path>,
    canonical_base: Option<&Path>,
    resume: &ResumeMode,
    seen_dbs: &mut HashSet<PathBuf>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> SummaryIndex {
    let mut index = SummaryIndex::default();
    let conv_dir = base.join("conversations");
    let has_conv_dir = conv_dir.is_dir();
    let Some(conn) = open_db(&base.join("conversation_summaries.db")) else {
        return index;
    };
    let sql = "SELECT conversation_id, title, workspace_uris, preview, last_modified_time, step_count, nesting_depth, agent_name FROM conversation_summaries";
    let fallback = "SELECT conversation_id, title, workspace_uris, preview, last_modified_time, 1, 0, '' FROM conversation_summaries";
    let Ok(mut query) = conn.prepare(sql).or_else(|_| conn.prepare(fallback)) else {
        return index;
    };
    let Ok(rows) = query.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            r.get::<_, Option<String>>(3)?.unwrap_or_default(),
            r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            r.get::<_, Option<i64>>(5)?.unwrap_or(1),
            r.get::<_, Option<i64>>(6)?.unwrap_or(0),
            r.get::<_, Option<String>>(7)?.unwrap_or_default(),
        ))
    }) else {
        return index;
    };
    let mut had_row_err = false;
    for row in rows {
        if cancelled() {
            break;
        }
        let Ok((id, title, uris, preview, modified, step_count, nesting_depth, agent_name)) = row
        else {
            had_row_err = true;
            continue;
        };
        if !valid_session_id(&id) {
            continue;
        }
        if nesting_depth > 0 || !agent_name.is_empty() {
            index.subagents.insert(id);
            continue;
        }
        if step_count <= 0 {
            continue;
        }
        let conv_db = db_file(&conv_dir, canonical_base, &id);
        if has_conv_dir
            && conv_db.is_none()
            && valid_transcript(root, canonical_root, &id).is_none()
        {
            continue;
        }
        if conv_db.as_ref().is_some_and(|db_path| {
            seen_dbs.insert(db_path.clone());
            is_non_main_trajectory(db_path)
        }) {
            continue;
        }
        let project_dir = serde_json::from_str::<Vec<String>>(&uris)
            .ok()
            .and_then(|v| v.into_iter().next())
            .and_then(|uri| url::Url::parse(&uri).ok()?.to_file_path().ok())
            .map(|p| p.to_string_lossy().into_owned());
        let last_active_at = parse_timestamp_to_ms(&Value::String(modified.clone()))
            .or_else(|| {
                chrono::NaiveDateTime::parse_from_str(&modified, "%Y-%m-%d %H:%M:%S%.f")
                    .ok()
                    .map(|t| t.and_utc().timestamp_millis())
            })
            .filter(|&ms| ms > 0);
        let title = title.trim();
        let preview_text = user_request(preview.trim()).trim();
        let title = (!title.is_empty())
            .then(|| title.to_string())
            .or_else(|| (!preview_text.is_empty()).then(|| truncate_summary(preview_text, 80)));
        index.sessions.insert(
            id.clone(),
            SessionMeta {
                provider_id: "agy".into(),
                session_id: id.clone(),
                title,
                summary: (!preview_text.is_empty()).then(|| truncate_summary(preview_text, 160)),
                project_dir,
                created_at: None,
                last_active_at,
                source_path: None,
                resume_command: resume.command(&id),
                ..SessionMeta::default()
            },
        );
    }
    if !had_row_err {
        index.has_db = true;
    }
    index
}

/// agy stores each prompt wrapped in `<USER_REQUEST>`, followed by context it adds itself
/// (`<ADDITIONAL_METADATA>`, `<USER_SETTINGS_CHANGE>`, ...). T3 Code's ACP bridge may further
/// wrap the first turn with `<t3_code_instructions>...</t3_code_instructions>` and
/// `<user_request>...</user_request>`. Only the user's text is shown.
fn user_request(content: &str) -> &str {
    let extracted = content
        .split_once("<USER_REQUEST>")
        .and_then(|(_, rest)| rest.split_once("</USER_REQUEST>"))
        .map(|(inner, _)| inner.trim());
    let candidate = extracted.unwrap_or_else(|| content.trim());
    if candidate.starts_with("<t3_code_instructions>") {
        if let Some((_, after_instructions)) = candidate.split_once("</t3_code_instructions>") {
            if let Some((_, after_open)) = after_instructions.split_once("<user_request>") {
                if let Some((prompt, _)) = after_open.split_once("</user_request>") {
                    return prompt.trim();
                }
            }
        }
        if candidate == "<t3_code_instructions>" {
            return "";
        }
    }
    extracted.unwrap_or(content)
}

/// agy 把模型切换写进会话正文：`changed setting \`Model Selection\` from X to Y`。
/// 逐条响应本身通常没有模型字段，按 step 顺序继承最近一次切换即可还原当时的模型。
pub(crate) fn model_from_settings_change(content: &str) -> Option<String> {
    let start = content.find("Model Selection")?;
    let rest = &content[start..];
    let to = rest.find(" to ")? + 4;
    let tail = &rest[to..];
    // 模型名里本身有点（Gemini 3.8），只把「句号 + 空格」当成句子结束。
    let end = tail
        .find(". ")
        .or_else(|| tail.find('\n'))
        .or_else(|| tail.find('`'))
        .unwrap_or(tail.len());
    let model = tail[..end].trim().trim_matches('.').trim();
    if model.is_empty() || model.eq_ignore_ascii_case("none") {
        None
    } else {
        Some(model.to_string())
    }
}

pub(crate) fn timestamp(value: &Value) -> Option<i64> {
    parse_timestamp_to_ms(&value["created_at"])
}

pub fn delete_session(root: &Path, path: &Path, session_id: &str) -> Result<bool, String> {
    if !valid_session_id(session_id) {
        return Err(crate::t!("Invalid Antigravity session ID", "Antigravity 会话 ID 无效").into());
    }
    let expected = root
        .join(session_id)
        .join(".system_generated")
        .join("logs")
        .join("transcript_full.jsonl");
    if path != expected {
        return Err(crate::t!(
            format!("Unexpected Antigravity session source: {}", path.display()),
            format!("Antigravity 会话来源异常：{}", path.display())
        ));
    }
    let app_dir = root
        .parent()
        .filter(|_| root.file_name().is_some_and(|name| name == "brain"))
        .filter(|dir| {
            dir.file_name()
                .is_some_and(|name| name == "antigravity-cli")
        })
        .ok_or(crate::t!(
            "Delete this session in Antigravity to keep its index and summaries consistent",
            "请在 Antigravity 中删除此会话，以保持索引和摘要一致"
        ))?;

    if validate_source(path)? != root {
        return Err(crate::t!(
            "Invalid Antigravity session root",
            "Antigravity 会话目录无效"
        )
        .into());
    }
    for target in [
        app_dir.join("presence").join(format!("{session_id}.lock")),
        app_dir.join("jetbox_summaries_proto.pb"),
        app_dir.join("conversation_summaries.db"),
        app_dir.join("conversation_summaries.db-wal"),
        app_dir.join("conversation_summaries.db-shm"),
        app_dir
            .join("conversations")
            .join(format!("{session_id}.db")),
        app_dir
            .join("conversations")
            .join(format!("{session_id}.db-wal")),
        app_dir
            .join("conversations")
            .join(format!("{session_id}.db-shm")),
        app_dir
            .join("annotations")
            .join(format!("{session_id}.pbtxt")),
    ] {
        if !safe_path(&target) {
            return Err(crate::t!(
                "Refusing a symlink in Antigravity session data",
                "拒绝访问 Antigravity 会话数据中的符号链接"
            )
            .into());
        }
    }
    // agy holds this lock while the conversation is open; keep it until the files are gone.
    let presence = app_dir.join("presence").join(format!("{session_id}.lock"));
    let presence_lock = lock_presence(&presence)?;

    let jetbox_path = app_dir.join("jetbox_summaries_proto.pb");
    let jetbox = match fs::read(&jetbox_path) {
        Ok(bytes) => Some(jetbox_without(&bytes, session_id)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            return Err(crate::t!(
                format!("Cannot read Antigravity conversation index: {e}"),
                format!("无法读取 Antigravity 会话索引：{e}")
            ))
        }
    };

    delete_summary_rows(&app_dir.join("conversation_summaries.db"), session_id)?;
    if let Some(Some(bytes)) = jetbox {
        crate::config::atomic_write_private(&jetbox_path, &bytes).map_err(|e| {
            crate::t!(
                format!("Cannot update Antigravity conversation index: {e}"),
                format!("无法更新 Antigravity 会话索引：{e}")
            )
        })?;
    }

    let conversation = app_dir
        .join("conversations")
        .join(format!("{session_id}.db"));
    let cache_key = trajectory_cache_key(&conversation);
    ignore_missing(&conversation, fs::remove_file(&conversation))?;
    TRAJECTORY_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&cache_key);
    for file in [
        wal_sibling_path(&conversation),
        conversation.with_extension("db-shm"),
        app_dir
            .join("annotations")
            .join(format!("{session_id}.pbtxt")),
    ] {
        ignore_missing(&file, fs::remove_file(&file))?;
    }
    let brain_dir = root.join(session_id);
    ignore_missing(&brain_dir, fs::remove_dir_all(&brain_dir))?;
    // Windows cannot delete a file this process still has open.
    drop(presence_lock);
    ignore_missing(&presence, fs::remove_file(&presence))?;
    Ok(true)
}

// `rust-version` in Cargo.toml is stale (dependencies already need 1.88); the pinned
// toolchain (rust-toolchain.toml) has `File::try_lock`.
#[allow(clippy::incompatible_msrv)]
fn lock_presence(path: &Path) -> Result<Option<fs::File>, String> {
    let file = match fs::OpenOptions::new().read(true).write(true).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(crate::t!(
                format!("Cannot check whether agy is using this session: {e}"),
                format!("无法检查 agy 是否正在使用此会话：{e}")
            ))
        }
    };
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Err(crate::t!(
            "This conversation is open in agy. Close it there before deleting",
            "此会话正在 agy 中打开。请先关闭再删除"
        )
        .into()),
        Err(fs::TryLockError::Error(e)) => Err(crate::t!(
            format!("Cannot check whether agy is using this session: {e}"),
            format!("无法检查 agy 是否正在使用此会话：{e}")
        )),
    }
}

fn delete_summary_rows(db: &Path, session_id: &str) -> Result<(), String> {
    if !db.exists() {
        return Ok(());
    }
    let err = |e: rusqlite::Error| {
        crate::t!(
            format!("Cannot update Antigravity conversation list: {e}"),
            format!("无法更新 Antigravity 会话列表：{e}")
        )
    };
    let mut conn = rusqlite::Connection::open(db).map_err(err)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(err)?;
    let tx = conn.transaction().map_err(err)?;
    for table in [
        "conversation_summaries",
        "conversations_fts",
        "conversation_parents",
    ] {
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = ?1)",
                [table],
                |row| row.get(0),
            )
            .map_err(err)?;
        if exists {
            tx.execute(
                &format!("DELETE FROM {table} WHERE conversation_id = ?1"),
                [session_id],
            )
            .map_err(err)?;
        }
    }
    tx.commit().map_err(err)
}

fn ignore_missing(path: &Path, result: std::io::Result<()>) -> Result<(), String> {
    match result {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(crate::t!(
            format!("Failed to delete {}: {e}", path.display()),
            format!("无法删除 {}：{e}", path.display())
        )),
    }
}

/// `jetbox_summaries_proto.pb` is a `map<string, Summary>`: repeated top-level field 1, each a
/// message whose field 1 is the conversation id. Returns the file without that id's entry, or
/// `None` when it has none. Any other layout is refused rather than rewritten.
fn jetbox_without(bytes: &[u8], session_id: &str) -> Result<Option<Vec<u8>>, String> {
    let unknown = || {
        crate::t!(
            "Unrecognized Antigravity conversation index; delete this session in agy",
            "无法识别 Antigravity 会话索引；请在 agy 中删除此会话"
        )
        .to_string()
    };
    let mut kept = Vec::with_capacity(bytes.len());
    let mut dropped = false;
    let mut rest = bytes;
    while !rest.is_empty() {
        let (field, wire, body, len) = proto_field(rest).ok_or_else(unknown)?;
        if field != 1 || wire != 2 {
            return Err(unknown());
        }
        let (key_field, key_wire, key, _) = proto_field(body).ok_or_else(unknown)?;
        if key_field != 1 || key_wire != 2 {
            return Err(unknown());
        }
        if key == session_id.as_bytes() {
            dropped = true;
        } else {
            kept.extend_from_slice(&rest[..len]);
        }
        rest = &rest[len..];
    }
    Ok(dropped.then_some(kept))
}

/// One length-delimited field: `(field number, wire type, payload, bytes consumed)`. Other wire
/// types are reported with an empty payload so the caller can reject them.
fn proto_field(bytes: &[u8]) -> Option<(u64, u8, &[u8], usize)> {
    fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = *bytes.get(*at)?;
            *at += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }
    let mut at = 0;
    let key = varint(bytes, &mut at)?;
    let wire = (key & 7) as u8;
    if wire != 2 {
        return Some((key >> 3, wire, &[], at));
    }
    let len = usize::try_from(varint(bytes, &mut at)?).ok()?;
    let end = at.checked_add(len).filter(|end| *end <= bytes.len())?;
    Some((key >> 3, wire, &bytes[at..end], end))
}

const MAX_TRANSCRIPT_BYTES: u64 = 128 * 1024 * 1024;

/// Refuse traversal and symlinks before touching native data, including SQLite sidecars.
fn safe_path(path: &Path) -> bool {
    !path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
        && path.ancestors().all(|p| match fs::symlink_metadata(p) {
            Ok(m) => !m.file_type().is_symlink(),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        })
}

pub(crate) fn validate_source(path: &Path) -> Result<PathBuf, String> {
    for root in session_roots() {
        if let Ok(relative) = path.strip_prefix(&root) {
            let parts: Vec<_> = relative.components().collect();
            if parts.len() == 4
                && parts[0].as_os_str().to_str().is_some_and(valid_session_id)
                && parts[1].as_os_str() == ".system_generated"
                && parts[2].as_os_str() == "logs"
                && parts[3].as_os_str() == "transcript_full.jsonl"
                && safe_path(path)
                && path.is_file()
            {
                return Ok(root);
            }
        }
    }
    Err(crate::t!(
        "Invalid Antigravity transcript path",
        "Antigravity 文稿路径无效"
    )
    .into())
}

pub(crate) fn indexed_records(
    path: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<(u64, u64, u64, Value)>, String> {
    validate_source(path)?;
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > MAX_TRANSCRIPT_BYTES {
        return Err(crate::t!(
            "Antigravity transcript exceeds the read limit",
            "Antigravity 文稿超出读取限制"
        )
        .into());
    }
    let mut reader = BufReader::new(file.take(MAX_TRANSCRIPT_BYTES + 1));
    let mut steps = BTreeMap::new();
    let mut offset = 0u64;
    let mut line = Vec::new();
    loop {
        if cancelled() {
            return Err(crate::t!("Session read cancelled", "会话读取已取消").into());
        }
        line.clear();
        let n = reader
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if offset.saturating_add(n as u64) > MAX_TRANSCRIPT_BYTES {
            return Err(crate::t!(
                "Antigravity transcript exceeds the read limit",
                "Antigravity 文稿超出读取限制"
            )
            .into());
        }
        if let Ok(value) = serde_json::from_slice::<Value>(&line) {
            if let Some(index) = value["step_index"].as_u64() {
                steps.insert(index, (offset, n as u64, value));
            }
        }
        offset += n as u64;
    }
    Ok(steps
        .into_iter()
        .map(|(i, (o, n, v))| (i, o, n, v))
        .collect())
}

pub(crate) fn records(path: &Path) -> Result<Vec<Value>, String> {
    Ok(indexed_records(path, &|| false)?
        .into_iter()
        .map(|(_, _, _, v)| v)
        .collect())
}

pub(crate) fn parse_transcript_value(value: &Value) -> Option<SessionMessage> {
    let kind = value["type"].as_str()?;
    let role = match kind {
        "USER_INPUT" => "user",
        "PLANNER_RESPONSE" => "assistant",
        "SYSTEM_MESSAGE" | "ERROR_MESSAGE" | "CHECKPOINT" => "system",
        _ => "tool",
    };
    let raw = extract_text(&value["content"]);
    let mut content = if kind == "USER_INPUT" {
        user_request(&raw).trim().to_string()
    } else {
        raw
    };
    if let Some(calls) = value["tool_calls"].as_array() {
        for call in calls {
            if let Some(name) = call["name"].as_str() {
                if !content.is_empty() {
                    content.push('\n');
                }
                content.push_str(name);
                if !call["args"].is_null() {
                    content.push_str(&format!(" {}", call["args"]));
                }
            }
        }
    }
    (!content.is_empty()).then(|| SessionMessage {
        role: role.into(),
        content,
        ts: timestamp(value),
    })
}

pub(crate) fn load_messages_cancellable(
    path: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<SessionMessageBatch, String> {
    let mut builder = SessionMessageBatchBuilder::new();
    for (_, _, _, value) in indexed_records(path, cancelled)? {
        if cancelled() {
            return Err(crate::t!("Session read cancelled", "会话读取已取消").into());
        }
        if let Some(message) = parse_transcript_value(&value) {
            if builder.push(message).is_break() {
                break;
            }
        }
    }
    Ok(builder.finish())
}

pub(crate) fn search_session_cancellable(
    meta: &SessionMeta,
    needle: &str,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Option<SessionSearchHit> {
    let source = meta.source_path.as_ref()?;
    let mut snippets = Vec::new();
    for (_, _, _, v) in indexed_records(Path::new(source), cancelled).ok()? {
        if cancelled() {
            return None;
        }
        if let Some(message) = parse_transcript_value(&v) {
            if let Ok(Some(snippet)) =
                super::utils::build_snippet_cancellable(&message.content, needle, cancelled)
            {
                snippets.push(SearchSnippet {
                    role: message.role,
                    snippet,
                });
                if snippets.len() == 5 {
                    break;
                }
            }
        }
    }
    (!snippets.is_empty()).then(|| SessionSearchHit {
        provider_id: "agy".into(),
        session_id: meta.session_id.clone(),
        source_path: source.clone(),
        snippets,
    })
}

pub(crate) fn stream_sessions_cancellable(
    _store: Option<&ScanCacheStore>,
    _force: bool,
    on_session: &mut dyn FnMut(SessionMeta) -> ControlFlow<()>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<cache::StreamScanStats, cache::StreamScanStop> {
    let mut stats = cache::StreamScanStats::default();
    // Reconcile before emitting: a later native root can replace an earlier index-only
    // entry, including its resume scope. This retains one metadata row per session ID
    // across roots until discovery finishes; emitting provisional rows would leave
    // duplicate identities in the page manifest because source_path is part of its key.
    for meta in scan_roots(&session_sources(), cancelled)? {
        if cancelled() {
            return Err(cache::StreamScanStop::Cancelled);
        }
        stats.discovered += 1;
        stats.emitted += 1;
        if on_session(meta).is_break() {
            return Err(cache::StreamScanStop::Cancelled);
        }
    }
    Ok(stats)
}

#[cfg(test)]
mod tests;
