//! Watches split-test lane branches and queues a test run when a commit lands.
//!
//! This polls git refs rather than extending the filesystem watcher. A commit
//! to a branch that is not checked out never touches the working tree, so
//! `notify` structurally cannot see the event — there is nothing to watch.

use crate::state::AppState;
use rusqlite::OptionalExtension;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Fast enough to feel automatic, slow enough to be free.
const POLL: Duration = Duration::from_secs(3);

pub struct LaneWatcher {
    pub stop: Arc<AtomicBool>,
}

impl Drop for LaneWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Reads every local branch tip in one shot. Covers loose refs and packed-refs
/// because `for-each-ref` does, and hand-rolling that parsing is a bug farm.
fn branch_tips(root: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Ok(o) = crate::proc::command("git")
        .current_dir(root)
        .args(["for-each-ref", "--format=%(refname:short) %(objectname)", "refs/heads"])
        .output()
    else {
        return out;
    };
    for line in String::from_utf8_lossy(&o.stdout).lines() {
        if let Some((name, sha)) = line.trim().split_once(' ') {
            out.insert(name.to_string(), sha.to_string());
        }
    }
    out
}

pub fn start(core: Arc<AppState>, root: std::path::PathBuf) -> LaneWatcher {
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();

    std::thread::spawn(move || {
        // Seed with the current state so existing commits don't all fire at once
        // the moment Anchor opens.
        let mut seen = branch_tips(&root);

        while !stop2.load(Ordering::SeqCst) {
            std::thread::sleep(POLL);
            if stop2.load(Ordering::SeqCst) {
                break;
            }

            let now = branch_tips(&root);
            for (branch, sha) in &now {
                if seen.get(branch) == Some(sha) {
                    continue;
                }
                seen.insert(branch.clone(), sha.clone());

                // Only lanes. A commit on main is not an attempt.
                if !branch.starts_with("anchor/") {
                    continue;
                }

                // The branch must be a registered attempt, or there is nothing
                // to attach a result to.
                let attempt: Option<i64> = core
                    .with_db(|c| {
                        Ok(c.query_row(
                            "SELECT id FROM attempts WHERE branch = ?1",
                            [branch],
                            |r| r.get(0),
                        )
                        .optional()?)
                    })
                    .unwrap_or(None);
                let Some(attempt_id) = attempt else { continue };

                // If a run for this attempt is already queued or going, leave it
                // alone. A manual anchor_run_tests call must not be duplicated.
                let busy = core.runner.list().iter().any(|j| {
                    j.attempt_id == Some(attempt_id)
                        && matches!(
                            j.state,
                            crate::testing::JobState::Queued
                                | crate::testing::JobState::Preparing
                                | crate::testing::JobState::Running
                        )
                });
                if busy {
                    continue;
                }

                eprintln!("anchor: commit landed on {branch} — queueing tests");
                if let Err(e) =
                    crate::testing::start_job(core.clone(), branch.clone(), Some(attempt_id))
                {
                    eprintln!("anchor: could not queue tests for {branch}: {e}");
                }
            }
        }
    });

    LaneWatcher { stop }
}

/// True when every attempt in the task has a test result — the cue to open
/// Compare.
pub fn task_complete(core: &Arc<AppState>, task_id: i64) -> bool {
    core.with_db(|c| {
        let total: i64 =
            c.query_row("SELECT COUNT(*) FROM attempts WHERE task_id = ?1", [task_id], |r| {
                r.get(0)
            })?;
        let done: i64 = c.query_row(
            "SELECT COUNT(DISTINCT a.id) FROM attempts a
             JOIN test_runs t ON t.attempt_id = a.id
             WHERE a.task_id = ?1",
            [task_id],
            |r| r.get(0),
        )?;
        Ok(total > 0 && total == done)
    })
    .unwrap_or(false)
}

/// The most recent task whose attempts all have results, so the UI can jump
/// straight to it.
pub fn newest_complete_task(core: &Arc<AppState>) -> Option<i64> {
    core.with_db(|c| {
        Ok(c.query_row(
            "SELECT t.id FROM tasks t
             WHERE (SELECT COUNT(*) FROM attempts a WHERE a.task_id = t.id) > 0
               AND (SELECT COUNT(*) FROM attempts a WHERE a.task_id = t.id)
                 = (SELECT COUNT(DISTINCT a.id) FROM attempts a
                    JOIN test_runs r ON r.attempt_id = a.id WHERE a.task_id = t.id)
             ORDER BY t.created_at DESC LIMIT 1",
            [],
            |r| r.get::<_, i64>(0),
        )
        .optional()?)
    })
    .unwrap_or(None)
}
