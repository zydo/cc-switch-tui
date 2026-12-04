use crate::session_manager::{self, providers::agy};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn transcript(base: &Path, id: &str) -> PathBuf {
    let path = base
        .join("brain")
        .join(id)
        .join(".system_generated/logs/transcript_full.jsonl");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let rows = [
        json!({"step_index":0,"type":"USER_INPUT","content":"<USER_REQUEST>Hello AGY</USER_REQUEST><ADDITIONAL_METADATA>hidden</ADDITIONAL_METADATA>","created_at":"2026-11-21T10:00:00Z"}),
        json!({"step_index":1,"type":"PLANNER_RESPONSE","content":"draft"}),
        json!({"step_index":1,"type":"PLANNER_RESPONSE","content":"final response"}),
    ];
    fs::write(
        &path,
        rows.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    path
}

#[test]
fn native_session_list_latest_steps_search_resume_and_delete() {
    let temp = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
    let base = temp.path().join(".gemini/antigravity-cli");
    let path = transcript(&base, "session-1");
    let unrelated = transcript(&base, "session-2");
    let db = rusqlite::Connection::open(base.join("conversation_summaries.db")).unwrap();
    db.execute_batch("CREATE TABLE conversation_summaries(conversation_id TEXT, title TEXT, workspace_uris TEXT, preview TEXT, last_modified_time TEXT, step_count INTEGER, nesting_depth INTEGER, agent_name TEXT); INSERT INTO conversation_summaries VALUES ('session-1','Native title','[]','preview','2026-11-21T10:00:00Z',2,0,''); INSERT INTO conversation_summaries VALUES ('session-2','Other','[]','','2026-11-21T10:00:00Z',2,0,'');").unwrap();
    let sessions = agy::scan_sessions();
    let session = sessions
        .iter()
        .find(|s| s.session_id == "session-1")
        .unwrap();
    assert_eq!(session.title.as_deref(), Some("Native title"));
    assert_eq!(
        session.resume_command.as_deref(),
        Some("agy --conversation=session-1")
    );
    let messages = session_manager::load_messages("agy", path.to_str().unwrap()).unwrap();
    assert_eq!(messages.messages.len(), 2);
    assert_eq!(messages.messages[0].content, "Hello AGY");
    assert_eq!(messages.messages[1].content, "final response");
    assert_eq!(
        session_manager::search_sessions_in(&sessions, "final response").len(),
        2
    );
    assert!(session_manager::delete_session("agy", "session-1", path.to_str().unwrap()).unwrap());
    assert!(!path.exists());
    assert!(unrelated.exists());
    assert_eq!(
        db.query_row("SELECT count(*) FROM conversation_summaries", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn desktop_and_private_profiles_use_their_actual_resume_scope() {
    let temp = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
    let home = temp.path();
    let desktop = transcript(&home.join(".gemini/antigravity"), "desktop-1");
    let profile = home.join(".cc-switch-tui/agy/profile with spaces");
    transcript(&profile.join("antigravity-cli"), "private-1");
    let sessions = agy::scan_sessions();
    assert!(sessions
        .iter()
        .find(|s| s.session_id == "desktop-1")
        .unwrap()
        .resume_command
        .is_none());
    let command = sessions
        .iter()
        .find(|s| s.session_id == "private-1")
        .unwrap()
        .resume_command
        .as_ref()
        .unwrap();
    assert!(command.contains("--gemini_dir="));
    assert!(command.contains("profile with spaces"));
    assert!(command.ends_with("--conversation=private-1"));
    assert!(
        session_manager::delete_session("agy", "desktop-1", desktop.to_str().unwrap()).is_err()
    );
    assert!(desktop.exists());
}

#[cfg(unix)]
#[test]
fn symlinked_native_index_is_rejected_before_any_deletion() {
    let temp = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
    let home = temp.path();
    let base = home.join(".gemini/antigravity-cli");
    let path = transcript(&base, "session-1");
    let outside = home.join("outside-index");
    fs::write(&outside, b"untouched").unwrap();
    std::os::unix::fs::symlink(&outside, base.join("jetbox_summaries_proto.pb")).unwrap();
    assert!(session_manager::delete_session("agy", "session-1", path.to_str().unwrap()).is_err());
    assert!(path.exists());
    assert_eq!(fs::read(&outside).unwrap(), b"untouched");
    assert!(
        session_manager::delete_session("agy", "../outside-index", path.to_str().unwrap()).is_err()
    );
    fs::remove_file(base.join("jetbox_summaries_proto.pb")).unwrap();
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&outside, &path).unwrap();
    assert!(session_manager::load_messages("agy", path.to_str().unwrap()).is_err());
}

#[test]
fn production_manifest_reconciles_index_only_cli_with_desktop_transcript() {
    let temp = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
    let cli = temp.path().join(".gemini/antigravity-cli");
    fs::create_dir_all(&cli).unwrap();
    let db = rusqlite::Connection::open(cli.join("conversation_summaries.db")).unwrap();
    db.execute_batch("CREATE TABLE conversation_summaries(conversation_id TEXT, title TEXT, workspace_uris TEXT, preview TEXT, last_modified_time TEXT, step_count INTEGER, nesting_depth INTEGER, agent_name TEXT); INSERT INTO conversation_summaries VALUES ('shared-1','Stale CLI title','[]','preview','2026-11-21T10:00:00Z',2,0,'');").unwrap();
    drop(db);
    let desktop_path = transcript(&temp.path().join(".gemini/antigravity"), "shared-1");
    // Exercise the production provider stream and manifest identity handling, not the
    // eager compatibility scan. An index-only CLI row must yield its entire resume scope.
    let manifest = session_manager::build_fresh_session_manifest("agy").unwrap();
    assert_eq!(manifest.total_rows(), 1);
    let page = manifest.load_page(0).unwrap();
    assert_eq!(page.rows.len(), 1);
    let row = &page.rows[0];
    assert_eq!(row.session_id, "shared-1");
    assert_eq!(row.source_path.as_deref(), desktop_path.to_str());
    assert_eq!(row.title.as_deref(), Some("Hello AGY"));
    assert!(row.resume_command.is_none());

    // Once both roots have transcripts, the first native root wins consistently.
    let cli_path = transcript(&cli, "shared-1");
    let manifest = session_manager::build_fresh_session_manifest("agy").unwrap();
    assert_eq!(manifest.total_rows(), 1);
    let page = manifest.load_page(0).unwrap();
    assert_eq!(page.rows[0].source_path.as_deref(), cli_path.to_str());
    assert_eq!(
        page.rows[0].resume_command.as_deref(),
        Some("agy --conversation=shared-1")
    );
}

#[test]
fn production_scan_cancellation_does_not_emit_reconciled_partial_rows() {
    let temp = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
    transcript(&temp.path().join(".gemini/antigravity-cli"), "session-1");
    let mut emitted = 0;
    let result = super::stream_sessions_cancellable(
        None,
        false,
        &mut |_| {
            emitted += 1;
            std::ops::ControlFlow::Continue(())
        },
        &|| true,
    );
    assert!(matches!(
        result,
        Err(session_manager::cache::StreamScanStop::Cancelled)
    ));
    assert_eq!(emitted, 0);
}
