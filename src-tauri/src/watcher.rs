use crate::git;
use crate::state::{now_ms, AppState};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use rusqlite::params;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const DEBOUNCE: Duration = Duration::from_millis(300);
/// Ceiling so a long stream of saves still flushes rather than starving.
const MAX_HOLD: Duration = Duration::from_millis(2000);

const HARD_IGNORE: [&str; 6] = [".git", "node_modules", "target", "dist", ".anchor", ".venv"];

fn rel_path(root: &Path, p: &Path) -> Option<String> {
    let rel = p.strip_prefix(root).ok()?;
    Some(rel.to_string_lossy().replace('\\', "/"))
}

fn hard_ignored(rel: &str) -> bool {
    rel.split('/').any(|seg| HARD_IGNORE.contains(&seg))
}

/// Starts the debounced watcher. Returns the watcher handle, which the caller
/// must keep alive — dropping it stops the watch.
pub fn start(app: AppHandle, root: PathBuf) -> anyhow::Result<RecommendedWatcher> {
    let (tx, rx) = channel();

    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = tx.send(res);
    })?;
    watcher.watch(&root, RecursiveMode::Recursive)?;

    std::thread::spawn(move || {
        let mut pending: HashSet<String> = HashSet::new();
        let mut first_seen: Option<Instant> = None;

        loop {
            match rx.recv_timeout(DEBOUNCE) {
                Ok(Ok(event)) => {
                    for p in event.paths {
                        if let Some(rel) = rel_path(&root, &p) {
                            if rel.is_empty() || hard_ignored(&rel) {
                                continue;
                            }
                            if pending.insert(rel) && first_seen.is_none() {
                                first_seen = Some(Instant::now());
                            }
                        }
                    }
                    if first_seen.map(|t| t.elapsed() >= MAX_HOLD).unwrap_or(false) {
                        flush(&app, &root, &mut pending);
                        first_seen = None;
                    }
                }
                Ok(Err(e)) => eprintln!("anchor: watch error: {e}"),
                Err(RecvTimeoutError::Timeout) => {
                    if !pending.is_empty() {
                        flush(&app, &root, &mut pending);
                        first_seen = None;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });

    Ok(watcher)
}

fn flush(app: &AppHandle, root: &Path, pending: &mut HashSet<String>) {
    let paths: Vec<String> = pending.drain().collect();
    let managed = app.state::<Arc<AppState>>();
    let state = managed.inner();

    for rel in paths {
        // Consult the repo's own ignore rules rather than reimplementing them.
        if git::is_ignored(root, &rel) {
            continue;
        }
        let Some((diff, added, removed)) = git::uncommitted_diff(root, &rel) else {
            continue;
        };

        let branch = git::current_branch(root);
        let res = state.with_db(|conn| {
            // Collapse repeated saves of the same uncommitted file: replace the
            // previous uncommitted row rather than growing one per keystroke.
            conn.execute(
                "DELETE FROM edits WHERE commit_sha IS NULL AND file_path = ?1",
                params![rel],
            )?;
            conn.execute(
                "INSERT INTO edits
                   (prompt_id, session_id, file_path, diff, lines_added, lines_removed,
                    commit_sha, branch, created_at, correlation_confidence)
                 VALUES (NULL, NULL, ?1, ?2, ?3, ?4, NULL, ?5, ?6, NULL)",
                params![rel, diff, added, removed, branch, now_ms()],
            )?;
            Ok(())
        });

        if let Err(e) = res {
            eprintln!("anchor: could not record edit for {rel}: {e}");
        }
    }

    state.refresh_edit_count();
    if let Ok(mut s) = state.sync.lock() {
        s.last_sync_ms = Some(now_ms());
    }
}
