use crate::config::AppConfig;
use crate::db::models::*;
use crate::db::{queries, seed};
use crate::project::ProjectInfo;
use crate::state::{AppState, SyncStatus};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

type R<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/* ------------------------------------------------------------- project -- */

#[tauri::command]
pub fn get_config(state: State<Arc<AppState>>) -> R<AppConfig> {
    state.config.lock().map(|c| c.clone()).map_err(err)
}

#[tauri::command]
pub fn get_project_info(state: State<Arc<AppState>>) -> R<Option<ProjectInfo>> {
    state.project.lock().map(|p| p.clone()).map_err(err)
}

#[tauri::command]
pub fn set_project_path(app: AppHandle, path: String) -> R<ProjectInfo> {
    let state = app.state::<Arc<AppState>>();
    let info = ProjectInfo::probe(&PathBuf::from(&path)).map_err(err)?;
    let root = PathBuf::from(&info.path);

    // Refuse rather than half-load. Without git there is no history to read and
    // no branch to test, so every view would be permanently empty.
    if !info.is_git_repo {
        return Err(format!(
            "{} is not a git repository. Anchor reads git history to know what \
             changed and tests branches to compare attempts — neither works here. \
             Run `git init` first, or choose a folder that already has a .git \
             directory.",
            info.path
        ));
    }

    {
        let mut cfg = state.config.lock().map_err(err)?;
        cfg.project_path = Some(info.path.clone());
        // A new project invalidates the previous project's detected command.
        cfg.test_command = None;
    }
    {
        let mut p = state.project.lock().map_err(err)?;
        *p = Some(info.clone());
    }
    {
        let mut s = state.sync.lock().map_err(err)?;
        *s = SyncStatus::default();
    }

    state.open_db_for(&root).map_err(err)?;
    state.refresh_edit_count();
    state.persist().map_err(err)?;

    drop(state);
    restart_watcher(&app);
    Ok(info)
}

/// Shallow merge of a partial config. Unknown keys are ignored rather than
/// rejected so an older UI cannot corrupt a newer config.
#[tauri::command]
pub fn update_config(state: State<Arc<AppState>>, patch: Value) -> R<AppConfig> {
    let mut cfg = state.config.lock().map_err(err)?;
    let mut current = serde_json::to_value(&*cfg).map_err(err)?;

    if let (Some(base), Some(p)) = (current.as_object_mut(), patch.as_object()) {
        for (k, v) in p {
            if base.contains_key(k) {
                base.insert(k.clone(), v.clone());
            }
        }
    }

    *cfg = serde_json::from_value(current).map_err(err)?;
    let out = cfg.clone();
    drop(cfg);

    state.persist().map_err(err)?;
    Ok(out)
}

#[tauri::command]
pub fn get_sync_status(state: State<Arc<AppState>>) -> R<SyncStatus> {
    state.sync.lock().map(|s| s.clone()).map_err(err)
}

/* ------------------------------------------------------------- queries -- */

#[tauri::command]
pub fn get_files(state: State<Arc<AppState>>) -> R<Vec<FileEntry>> {
    state.with_db(queries::get_files).map_err(err)
}

#[tauri::command]
pub fn get_edits_for_file(state: State<Arc<AppState>>, path: String) -> R<Vec<Edit>> {
    state
        .with_db(|c| queries::get_edits_for_file(c, &path))
        .map_err(err)
}

#[tauri::command]
pub fn get_edit_detail(state: State<Arc<AppState>>, edit_id: i64) -> R<Option<EditDetail>> {
    state
        .with_db(|c| queries::get_edit_detail(c, edit_id))
        .map_err(err)
}

#[tauri::command]
pub fn get_tasks(state: State<Arc<AppState>>) -> R<Vec<Task>> {
    state.with_db(queries::get_tasks).map_err(err)
}

#[tauri::command]
pub fn get_attempts_for_task(state: State<Arc<AppState>>, task_id: i64) -> R<Vec<Attempt>> {
    state
        .with_db(|c| queries::get_attempts_for_task(c, task_id))
        .map_err(err)
}

#[tauri::command]
pub fn get_attempt_detail(state: State<Arc<AppState>>, attempt_id: i64) -> R<Option<AttemptDetail>> {
    state
        .with_db(|c| queries::get_attempt_detail(c, attempt_id))
        .map_err(err)
}

#[tauri::command]
pub fn get_test_run(state: State<Arc<AppState>>, attempt_id: i64) -> R<Option<TestRun>> {
    state
        .with_db(|c| queries::get_test_run_for_attempt(c, attempt_id))
        .map_err(err)
}

/* ----------------------------------------------------------- ingestion -- */

/// Runs off the UI thread. A 2000-commit repo takes real time to walk, and the
/// window must stay responsive while it does.
#[tauri::command]
pub async fn sync_git_history(app: AppHandle) -> R<i64> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Arc<AppState>>();
        let Some(root) = state.project_root() else {
            return Err("no project open".to_string());
        };
        if !root.join(".git").exists() {
            return Err("not a git repository".to_string());
        }

        if let Ok(mut s) = state.sync.lock() {
            s.indexing = true;
        }

        let result = state.with_db_mut(|conn| crate::git::sync_history(conn, &root));
        let _ = state.with_db(crate::db::rebuild_fts);

        state.refresh_edit_count();
        if let Ok(mut s) = state.sync.lock() {
            s.indexing = false;
            s.last_sync_ms = Some(crate::state::now_ms());
        }

        result.map(|n| n as i64).map_err(err)
    })
    .await
    .map_err(err)?
}

/// Discovery runs before any parsing and reports what it actually found, so a
/// changed or missing log format shows up as a report rather than a crash.
#[tauri::command]
pub fn discover_session_logs(state: State<Arc<AppState>>) -> R<crate::sessions::DiscoveryReport> {
    let root = state.project_root().ok_or("no project open")?;
    let override_dir = state
        .config
        .lock()
        .map_err(err)?
        .session_log_dir_override
        .clone()
        .map(PathBuf::from);

    let sources = crate::sessions::ingest::sources();
    let source = sources.first().ok_or("no session log sources compiled in")?;
    Ok(source.discover(&root, override_dir.as_deref()))
}

#[tauri::command]
pub async fn ingest_session_logs(app: AppHandle) -> R<i64> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Arc<AppState>>();
        let root = state.project_root().ok_or("no project open")?;
        let (override_dir, window) = {
            let cfg = state.config.lock().map_err(err)?;
            (
                cfg.session_log_dir_override.clone().map(PathBuf::from),
                cfg.correlation_window_mins,
            )
        };

        let sources = crate::sessions::ingest::sources();
        let source = sources.first().ok_or("no session log sources compiled in")?;
        let report = source.discover(&root, override_dir.as_deref());

        let Some(found) = report.found_root.clone() else {
            // Degraded mode is a supported state, not a failure.
            if let Ok(mut s) = state.sync.lock() {
                s.degraded_reason =
                    Some("no agent session data found — showing git history only".into());
            }
            return Ok(0);
        };

        let logs = source.load(Path::new(&found)).map_err(err)?;
        let outcome = state
            .with_db_mut(|conn| {
                crate::sessions::ingest::ingest(conn, &root, logs, window)
            })
            .map_err(err)?;
        let _ = state.with_db(crate::db::rebuild_fts);

        if let Ok(mut s) = state.sync.lock() {
            s.degraded_reason = None;
            s.last_sync_ms = Some(crate::state::now_ms());
        }
        Ok(outcome.correlated as i64)
    })
    .await
    .map_err(err)?
}

/// Restarts the watcher against the currently open project.
pub fn restart_watcher(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let Some(root) = state.project_root() else {
        return;
    };
    // Lane polling starts alongside the file watcher: a commit on a branch that
    // is not checked out is invisible to the filesystem watcher.
    if let Ok(mut slot) = state.lanes.lock() {
        *slot = Some(crate::lanes::start(state.inner().clone(), root.clone()));
    }

    match crate::watcher::start(app.clone(), root) {
        Ok(w) => {
            if let Ok(mut slot) = state.watcher.lock() {
                *slot = Some(w);
            }
        }
        Err(e) => {
            eprintln!("anchor: watcher failed to start: {e}");
            if let Ok(mut s) = state.sync.lock() {
                s.degraded_reason = Some(format!("file watching unavailable: {e}"));
            }
        }
    }
}

/* ----------------------------------------------------------------- tests -- */

#[tauri::command]
pub fn detect_test_command(state: State<Arc<AppState>>) -> R<Option<String>> {
    let root = state.project_root().ok_or("no project open")?;
    if let Some(existing) = state.config.lock().map_err(err)?.test_command.clone() {
        return Ok(Some(existing));
    }
    Ok(crate::testing::detect::detect(&root))
}

#[tauri::command]
pub fn run_tests_for_branch(
    app: AppHandle,
    branch: String,
    attempt_id: Option<i64>,
) -> R<i64> {
    crate::testing::start_job(app.state::<Arc<AppState>>().inner().clone(), branch, attempt_id)
}

#[tauri::command]
pub fn cancel_test_run(app: AppHandle, job_id: i64) -> R<()> {
    app.state::<Arc<AppState>>().runner.cancel(job_id);
    Ok(())
}

#[tauri::command]
pub fn list_test_jobs(app: AppHandle) -> R<Vec<crate::testing::TestJob>> {
    Ok(app.state::<Arc<AppState>>().runner.list())
}

/* ---------------------------------------------------------------- search -- */

#[tauri::command]
pub fn search_prompts(state: State<Arc<AppState>>, q: String) -> R<Vec<crate::db::search::SearchHit>> {
    state
        .with_db(|c| crate::db::search::search_prompts(c, &q))
        .map_err(err)
}

#[tauri::command]
pub fn search_diffs(state: State<Arc<AppState>>, q: String) -> R<Vec<crate::db::search::SearchHit>> {
    state
        .with_db(|c| crate::db::search::search_diffs(c, &q))
        .map_err(err)
}

/* --------------------------------------------------------------- compare -- */

#[tauri::command]
pub fn group_attempts(state: State<Arc<AppState>>) -> R<i64> {
    let root = state.project_root().ok_or("no project open")?;
    state
        .with_db_mut(|conn| crate::compare::group_attempts(conn, &root))
        .map(|n| n as i64)
        .map_err(err)
}

#[tauri::command]
pub fn set_attempt_task(state: State<Arc<AppState>>, attempt_id: i64, task_id: Option<i64>) -> R<()> {
    state
        .with_db(|conn| {
            conn.execute(
                "UPDATE attempts SET task_id = ?1 WHERE id = ?2",
                rusqlite::params![task_id, attempt_id],
            )?;
            Ok(())
        })
        .map_err(err)
}

#[tauri::command]
pub fn merge_attempt(
    state: State<Arc<AppState>>,
    attempt_id: i64,
    note: Option<String>,
) -> R<crate::compare::MergeResult> {
    let root = state.project_root().ok_or("no project open")?;
    state
        .with_db(|conn| crate::compare::merge_attempt(conn, &root, attempt_id, note))
        .map_err(err)
}

/* --------------------------------------------------------------- context -- */

#[tauri::command]
pub fn build_context_block(state: State<Arc<AppState>>) -> R<String> {
    state.with_db(crate::context::build_block).map_err(err)
}

#[tauri::command]
pub fn preview_context_write(state: State<Arc<AppState>>) -> R<crate::context::ContextPreview> {
    let root = state.project_root().ok_or("no project open")?;
    state
        .with_db(|c| crate::context::preview(c, &root))
        .map_err(err)
}

/// Writing to CLAUDE.md is the one thing Anchor does to a file the user owns,
/// so it is gated on the setting, is never automatic, and only ever replaces
/// the delimited block.
#[tauri::command]
pub fn apply_context_write(state: State<Arc<AppState>>, allow_create: bool) -> R<()> {
    let root = state.project_root().ok_or("no project open")?;
    if !state.config.lock().map_err(err)?.context_writeback_enabled {
        return Err("context writeback is off — enable it in settings first".into());
    }
    state
        .with_db(|c| crate::context::apply(c, &root, allow_create))
        .map_err(err)
}

/* ------------------------------------------------------------------ mcp -- */

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCall {
    pub id: i64,
    pub tool: String,
    pub arguments: String,
    pub result_summary: Option<String>,
    pub ok: bool,
    pub duration_ms: i64,
    pub created_at: i64,
    pub client: Option<String>,
}

/// The live feed. Newest first — this is the panel that lets the user see what
/// the agent asked Anchor to do.
#[tauri::command]
pub fn get_tool_calls(state: State<Arc<AppState>>, limit: Option<i64>) -> R<Vec<ToolCall>> {
    let limit = limit.unwrap_or(100).clamp(1, 500);
    state
        .with_db(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, tool, arguments, result_summary, ok, duration_ms, created_at, client
                 FROM tool_calls ORDER BY created_at DESC, id DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map([limit], |r| {
                Ok(ToolCall {
                    id: r.get(0)?,
                    tool: r.get(1)?,
                    arguments: r.get(2)?,
                    result_summary: r.get(3)?,
                    ok: r.get::<_, i64>(4)? != 0,
                    duration_ms: r.get(5)?,
                    created_at: r.get(6)?,
                    client: r.get(7)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .map_err(err)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpInfo {
    pub connected: bool,
    pub client: Option<String>,
    pub disabled: bool,
    pub last_call_ms: Option<i64>,
    /// The exact command to paste. Constructing this by hand is a needless
    /// source of setup failure.
    pub add_command: String,
    pub binary_path: String,
}

#[tauri::command]
pub fn get_mcp_info(state: State<Arc<AppState>>) -> R<McpInfo> {
    let root = state.project_root().ok_or("no project open")?;
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "anchor".into());

    // The serve process writes a heartbeat; it is a separate process, so this
    // is the only honest way for the app to know whether one is attached.
    let hb = root.join(".anchor").join("mcp-session.json");
    let (connected, client) = match std::fs::read_to_string(&hb) {
        Ok(s) => {
            let v: serde_json::Value = serde_json::from_str(&s).unwrap_or_default();
            let updated = v.get("updated_at").and_then(|x| x.as_i64()).unwrap_or(0);
            // Treat a stale heartbeat as disconnected rather than lying.
            let fresh = crate::state::now_ms() - updated < 60_000;
            (
                fresh,
                v.get("client").and_then(|c| c.as_str()).map(String::from),
            )
        }
        Err(_) => (false, None),
    };

    let last_call_ms = state
        .with_db(|conn| {
            // MAX() over an empty table still returns one row, holding NULL.
            Ok(conn.query_row("SELECT MAX(created_at) FROM tool_calls", [], |r| {
                r.get::<_, Option<i64>>(0)
            })?)
        })
        .unwrap_or(None);

    let disabled = state.config.lock().map(|c| c.agent_tools_disabled).unwrap_or(false);

    Ok(McpInfo {
        connected: connected && !disabled,
        client,
        disabled,
        last_call_ms,
        add_command: format!(
            "claude mcp add anchor -- \"{}\" serve --project \"{}\"",
            exe,
            root.display()
        ),
        binary_path: exe,
    })
}

/// The kill switch. Flips the flag the serve process checks before every call,
/// so an in-flight run is refused rather than completing.
#[tauri::command]
pub fn set_agent_tools_disabled(state: State<Arc<AppState>>, disabled: bool) -> R<()> {
    {
        let mut cfg = state.config.lock().map_err(err)?;
        cfg.agent_tools_disabled = disabled;
    }
    if let Ok(mut m) = state.mcp.lock() {
        m.disabled = disabled;
    }
    state.persist().map_err(err)?;
    Ok(())
}

/* ---------------------------------------------------------------- setup -- */

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupState {
    pub needed: bool,
    pub detected_command: Option<String>,
    pub add_command: String,
}

/// First-run state is a marker file inside the project, not a global flag —
/// setup is per project, and a second project deserves its own walkthrough.
#[tauri::command]
pub fn get_setup_state(state: State<Arc<AppState>>) -> R<SetupState> {
    let root = state.project_root().ok_or("no project open")?;
    let marker = root.join(".anchor").join("setup-complete");
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "anchor".into());

    Ok(SetupState {
        needed: !marker.exists(),
        detected_command: state
            .config
            .lock()
            .ok()
            .and_then(|c| c.test_command.clone())
            .or_else(|| crate::testing::detect::detect(&root)),
        add_command: format!(
            "claude mcp add anchor -- \"{}\" serve --project \"{}\"",
            exe,
            root.display()
        ),
    })
}

#[tauri::command]
pub fn complete_setup(state: State<Arc<AppState>>, test_command: Option<String>) -> R<()> {
    let root = state.project_root().ok_or("no project open")?;
    {
        let mut cfg = state.config.lock().map_err(err)?;
        cfg.test_command = test_command.filter(|s| !s.trim().is_empty());
    }
    state.persist().map_err(err)?;

    let dir = root.join(".anchor");
    std::fs::create_dir_all(&dir).map_err(err)?;
    std::fs::write(dir.join("setup-complete"), "1").map_err(err)?;
    Ok(())
}

/// Lets the UI jump to Compare on its own once every lane has a result.
#[tauri::command]
pub fn newest_complete_task(state: State<Arc<AppState>>) -> R<Option<i64>> {
    Ok(crate::lanes::newest_complete_task(state.inner()))
}

/* ----------------------------------------------------------------- dev -- */

/// Dev-only. A tool that ships with a convincing fake-data generator is
/// how it ends up lying to its user.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn seed_mock_data(state: State<Arc<AppState>>) -> R<String> {
    let msg = state.with_db_mut(seed::seed).map_err(err)?;
    // Any path that changes prompts or edits must refresh the search index,
    // or the palette silently returns nothing.
    state.with_db(crate::db::rebuild_fts).map_err(err)?;
    state.refresh_edit_count();
    Ok(msg)
}

#[cfg(debug_assertions)]
#[tauri::command]
pub fn clear_all_data(state: State<Arc<AppState>>) -> R<()> {
    state.with_db(seed::clear).map_err(err)?;
    state.with_db(crate::db::rebuild_fts).map_err(err)?;
    state.refresh_edit_count();
    Ok(())
}
