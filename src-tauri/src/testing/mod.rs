pub mod detect;
pub mod parsers;

use crate::state::{now_ms, AppState};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Comparing three attempts on a five-minute suite is a long wait. Two at a
/// time keeps the machine usable without serialising the whole comparison.
const MAX_CONCURRENT: usize = 2;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Queued,
    Preparing,
    Running,
    Done,
    Cancelled,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestJob {
    pub id: i64,
    pub branch: String,
    pub attempt_id: Option<i64>,
    pub state: JobState,
    pub message: Option<String>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub test_run_id: Option<i64>,
}

#[derive(Default)]
pub struct Runner {
    next_id: AtomicI64,
    jobs: Mutex<HashMap<i64, TestJob>>,
    cancels: Mutex<HashMap<i64, Arc<AtomicBool>>>,
    pids: Mutex<HashMap<i64, u32>>,
    slots: Mutex<usize>,
    slot_free: Condvar,
}

impl Runner {
    pub fn list(&self) -> Vec<TestJob> {
        let mut v: Vec<TestJob> = self
            .jobs
            .lock()
            .map(|j| j.values().cloned().collect())
            .unwrap_or_default();
        v.sort_by_key(|j| -j.started_at);
        v
    }

    pub fn cancel(&self, id: i64) {
        if let Ok(c) = self.cancels.lock() {
            if let Some(flag) = c.get(&id) {
                flag.store(true, Ordering::SeqCst);
            }
        }
        // Kill immediately rather than waiting for the poll loop to notice.
        let pid = self.pids.lock().ok().and_then(|p| p.get(&id).copied());
        if let Some(pid) = pid {
            kill_tree(pid);
        }
    }

    fn set<F: FnOnce(&mut TestJob)>(&self, id: i64, f: F) {
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(j) = jobs.get_mut(&id) {
                f(j);
            }
        }
    }
}

/// Windows has no process groups, so a plain kill orphans the test runner's
/// children. taskkill /T walks the tree.
fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let _ = crate::proc::command("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = crate::proc::command("kill")
            .args(["-9", &format!("-{pid}")])
            .status();
    }
}

/// A tool that executes any string an agent hands it is remote code execution
/// with extra steps. A command may only run if it is the project's configured
/// command, the auto-detected one, or an entry the user added to the whitelist
/// in settings. Nothing an agent sends can add to that list.
pub fn command_is_approved(command: &str, configured: Option<&str>, detected: Option<&str>, whitelist: &[String]) -> bool {
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let c = norm(command);
    if c.is_empty() {
        return false;
    }
    configured.map(|s| norm(s) == c).unwrap_or(false)
        || detected.map(|s| norm(s) == c).unwrap_or(false)
        || whitelist.iter().any(|s| norm(s) == c)
}

/// Turns a raw failure into something the user can act on. Every arm names the
/// thing that went wrong *and* where to fix it — "test run failed" tells nobody
/// anything on the day they hit it.
pub fn explain_failure(
    command: &str,
    output: &str,
    exit_code: i32,
    timed_out: bool,
    timeout_secs: u32,
    worktree: &Path,
) -> Option<String> {
    let lower = output.to_lowercase();

    if timed_out {
        return Some(format!(
            "`{command}` did not finish within {timeout_secs}s. Raise the limit in \
             Settings → Test timeout, or narrow the command."
        ));
    }

    // Windows and unix phrase a missing binary differently; both mean the same.
    let missing_cmd = lower.contains("is not recognized as an internal or external command")
        || lower.contains("command not found")
        || lower.contains("no such file or directory")
        || output.contains("인식되지 않습니다");
    if missing_cmd {
        let bin = command.split_whitespace().next().unwrap_or(command);
        return Some(format!(
            "`{bin}` was not found on PATH, so `{command}` could not run. Fix the \
             command in Settings → Test command, or make sure `{bin}` is installed \
             and on PATH for the process that launches Anchor."
        ));
    }

    let missing_deps = lower.contains("modulenotfounderror")
        || lower.contains("cannot find module")
        || lower.contains("no module named")
        || lower.contains("error: cannot find crate")
        || lower.contains("importerror");
    if missing_deps {
        return Some(format!(
            "The tests ran but their dependencies are missing from the worktree. \
             Anchor does not install dependencies. Install them in:\n  {}\n\
             (a worktree shares git objects with your repo, but not node_modules, \
             virtualenvs, or build caches)",
            worktree.display()
        ));
    }

    if exit_code != 0 && output.trim().is_empty() {
        return Some(format!(
            "`{command}` exited with code {exit_code} and printed nothing. That \
             usually means the command is wrong for this project — check \
             Settings → Test command."
        ));
    }

    None
}

/// Explains a worktree creation failure, naming who holds the branch.
pub fn explain_worktree_failure(root: &Path, branch: &str, stderr: &str) -> String {
    if stderr.contains("already checked out") || stderr.contains("is already used by worktree") {
        // Name the worktree that holds it rather than making the user hunt.
        if let Ok(out) = git(root, &["worktree", "list"]) {
            let holder = String::from_utf8_lossy(&out.stdout)
                .lines()
                .find(|l| l.contains(&format!("[{branch}]")))
                .map(|l| l.split_whitespace().next().unwrap_or("").to_string());
            if let Some(h) = holder {
                return format!(
                    "`{branch}` is already checked out in another worktree:\n  {h}\n\
                     Anchor tests with --detach so this should not normally happen; \
                     remove that worktree with `git worktree remove` and retry."
                );
            }
        }
        return format!("`{branch}` is already checked out in another worktree.");
    }
    if stderr.contains("not a valid object name") || stderr.contains("invalid reference") {
        return format!("branch `{branch}` does not exist in this repository");
    }
    format!("could not create a worktree for `{branch}`: {}", stderr.trim())
}

/// Removes worktrees left behind by a crashed run. Called on app and server
/// start; returns what it cleaned so the caller can log it rather than doing
/// it silently.
pub fn cleanup_orphaned_worktrees(root: &Path) -> Vec<String> {
    let mut cleaned = Vec::new();
    let dir = root.join(".anchor").join("worktrees");
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                cleanup_worktree(root, &p);
                cleaned.push(p.file_name().unwrap_or_default().to_string_lossy().to_string());
            }
        }
    }
    let _ = git(root, &["worktree", "prune"]);
    cleaned
}

fn sanitize(branch: &str) -> String {
    branch
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect()
}

fn git(root: &Path, args: &[&str]) -> std::io::Result<std::process::Output> {
    crate::proc::command("git").current_dir(root).args(args).output()
}

/// Removes the worktree and, if git refuses because a handle is still open,
/// prunes and deletes the directory so nothing is orphaned.
fn cleanup_worktree(root: &Path, path: &Path) {
    if !path.exists() {
        let _ = git(root, &["worktree", "prune"]);
        return;
    }
    let out = git(root, &["worktree", "remove", "--force", &path.to_string_lossy()]);
    let removed = out.map(|o| o.status.success()).unwrap_or(false);
    if !removed || path.exists() {
        let _ = std::fs::remove_dir_all(path);
        let _ = git(root, &["worktree", "prune"]);
    }
}

struct RunOutput {
    output: String,
    exit_code: i32,
    duration_ms: i64,
    timed_out: bool,
}

fn run_command(
    cwd: &Path,
    command: &str,
    timeout: Duration,
    cancel: &AtomicBool,
    on_spawn: impl FnOnce(u32),
) -> anyhow::Result<RunOutput> {
    // Rust escapes arguments the MSVC way, but cmd.exe does not parse them
    // that way — any test command containing quotes arrives mangled. raw_arg
    // passes the command line through exactly as the user typed it.
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = crate::proc::command("cmd");
        c.raw_arg(format!("/C {command}"));
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = crate::proc::command("sh");
        c.args(["-c", command]);
        c
    };

    let started = Instant::now();
    let mut child = cmd
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .spawn()?;

    on_spawn(child.id());

    // Drain both pipes on their own threads; a full pipe would otherwise
    // deadlock the child before it ever exits.
    let mut so = child.stdout.take();
    let mut se = child.stderr.take();
    // Read bytes, not a String. Console output on a non-English Windows is in
    // the OEM codepage, and `read_to_string` fails the whole read on invalid
    // UTF-8 — silently discarding the diagnostic output at the exact moment it
    // matters most. Lossy conversion keeps it readable.
    let t_out = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(s) = so.as_mut() {
            let _ = s.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });
    let t_err = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(s) = se.as_mut() {
            let _ = s.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    let mut timed_out = false;
    let exit_code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code().unwrap_or(-1);
        }
        if cancel.load(Ordering::SeqCst) {
            kill_tree(child.id());
            let _ = child.wait();
            break -1;
        }
        if started.elapsed() > timeout {
            timed_out = true;
            kill_tree(child.id());
            let _ = child.wait();
            break -1;
        }
        std::thread::sleep(Duration::from_millis(100));
    };

    let stdout = t_out.join().unwrap_or_default();
    let stderr = t_err.join().unwrap_or_default();

    Ok(RunOutput {
        output: format!("{stdout}{stderr}"),
        exit_code,
        duration_ms: started.elapsed().as_millis() as i64,
        timed_out,
    })
}

pub fn start_job(
    core: Arc<AppState>,
    branch: String,
    attempt_id: Option<i64>,
) -> Result<i64, String> {
    let state = &core;
    let root = state.project_root().ok_or("no project open")?;

    let (command, timeout_secs) = {
        let cfg = state.config.lock().map_err(|e| e.to_string())?;
        (
            cfg.test_command
                .clone()
                .or_else(|| detect::detect(&root))
                .ok_or("no test command configured — set one in settings")?,
            cfg.test_timeout_secs,
        )
    };

    let runner = &core.runner;
    let id = runner.next_id.fetch_add(1, Ordering::SeqCst) + 1;
    let cancel = Arc::new(AtomicBool::new(false));

    runner.jobs.lock().map_err(|e| e.to_string())?.insert(
        id,
        TestJob {
            id,
            branch: branch.clone(),
            attempt_id,
            state: JobState::Queued,
            message: None,
            started_at: now_ms(),
            finished_at: None,
            test_run_id: None,
        },
    );
    runner
        .cancels
        .lock()
        .map_err(|e| e.to_string())?
        .insert(id, cancel.clone());

    let core2 = core.clone();
    std::thread::spawn(move || {
        let runner = &core2.runner;

        // Wait for a free slot without blocking the UI thread.
        {
            let mut slots = runner.slots.lock().unwrap();
            while *slots >= MAX_CONCURRENT {
                if cancel.load(Ordering::SeqCst) {
                    runner.set(id, |j| {
                        j.state = JobState::Cancelled;
                        j.finished_at = Some(now_ms());
                    });
                    return;
                }
                let (g, _) = runner
                    .slot_free
                    .wait_timeout(slots, Duration::from_millis(250))
                    .unwrap();
                slots = g;
            }
            *slots += 1;
        }

        let result = execute(&core2, id, &root, &branch, attempt_id, &command, timeout_secs, &cancel);

        {
            let mut slots = runner.slots.lock().unwrap();
            *slots = slots.saturating_sub(1);
            runner.slot_free.notify_one();
        }
        runner.pids.lock().ok().map(|mut p| p.remove(&id));

        match result {
            Ok(run_id) => runner.set(id, |j| {
                if j.state != JobState::Cancelled {
                    j.state = JobState::Done;
                }
                j.test_run_id = run_id;
                j.finished_at = Some(now_ms());
            }),
            Err(e) => runner.set(id, |j| {
                if j.state != JobState::Cancelled {
                    j.state = JobState::Error;
                }
                j.message = Some(e);
                j.finished_at = Some(now_ms());
            }),
        }
    });

    Ok(id)
}

#[allow(clippy::too_many_arguments)]
fn execute(
    core: &Arc<AppState>,
    id: i64,
    root: &Path,
    branch: &str,
    attempt_id: Option<i64>,
    command: &str,
    timeout_secs: u32,
    cancel: &AtomicBool,
) -> Result<Option<i64>, String> {
    let runner = &core.runner;
    let state = core;

    runner.set(id, |j| j.state = JobState::Preparing);

    let wt_dir: PathBuf = root.join(".anchor").join("worktrees").join(sanitize(branch));
    // A leftover from a previous crash must not fail this run.
    cleanup_worktree(root, &wt_dir);
    std::fs::create_dir_all(wt_dir.parent().unwrap_or(root)).ok();

    // --detach so the branch can stay checked out in the user's own tree.
    let add = git(
        root,
        &["worktree", "add", "--detach", &wt_dir.to_string_lossy(), branch],
    )
    .map_err(|e| format!("git worktree add failed to launch: {e} (is git on PATH?)"))?;

    if !add.status.success() {
        let stderr = String::from_utf8_lossy(&add.stderr).to_string();
        cleanup_worktree(root, &wt_dir);
        return Err(explain_worktree_failure(root, branch, &stderr));
    }

    let commit_sha = git(root, &["rev-parse", branch])
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    runner.set(id, |j| j.state = JobState::Running);

    let run = run_command(
        &wt_dir,
        command,
        Duration::from_secs(timeout_secs as u64),
        cancel,
        |pid| {
            if let Ok(mut p) = runner.pids.lock() {
                p.insert(id, pid);
            }
        },
    );

    // Whatever happened, the worktree goes away.
    let outcome = match run {
        Ok(r) => r,
        Err(e) => {
            cleanup_worktree(root, &wt_dir);
            return Err(format!("could not run `{command}`: {e}"));
        }
    };
    cleanup_worktree(root, &wt_dir);

    if cancel.load(Ordering::SeqCst) {
        runner.set(id, |j| j.state = JobState::Cancelled);
        return Ok(None);
    }

    let parsed = parsers::parse_output(&outcome.output, outcome.exit_code);

    // A specific, actionable explanation beats "test run failed" every time.
    let message = explain_failure(
        command,
        &outcome.output,
        outcome.exit_code,
        outcome.timed_out,
        timeout_secs,
        &wt_dir,
    )
    .or_else(|| {
        (!parsed.counts_known).then(|| {
            format!(
                "`{command}` exited {} but no output parser recognised its format, \
                 so only the exit code is known. Counts are shown as unknown rather \
                 than guessed.",
                outcome.exit_code
            )
        })
    });
    if let Some(m) = message.clone() {
        runner.set(id, |j| j.message = Some(m));
    }

    // Flaky: the same command on the same commit disagreeing with itself.
    //
    // Only runs with known counts can disagree. A run whose output no parser
    // recognised stores 0/0 or 0/1 as a placeholder — that is "the suite did
    // not report", not a verdict, and comparing against it manufactures
    // flakiness out of a misconfigured command. The common path is exactly
    // that: the test command is wrong, the user fixes it, and the first real
    // result gets branded flaky. A false flaky is expensive — it outranks
    // pass and fail in `status_of`, and `context.rs` drops flaky runs from the
    // CLAUDE.md block, so a genuine failure silently stops reaching the agent.
    let flaky = parsed.counts_known
        && state
            .with_db(|conn| {
                let Some(sha) = commit_sha.as_ref() else {
                    return Ok(false);
                };
                let prev: Option<(i64, i64)> = conn
                    .query_row(
                        "SELECT passed, failed FROM test_runs
                         WHERE command = ?1 AND commit_sha = ?2 AND counts_known = 1
                         ORDER BY created_at DESC LIMIT 1",
                        params![command, sha],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                Ok(match prev {
                    Some((p, f)) => p != parsed.passed || f != parsed.failed,
                    None => false,
                })
            })
            .unwrap_or(false);

    let names = serde_json::to_string(&parsed.failed_names).unwrap_or_else(|_| "[]".into());

    let run_id = state
        .with_db(|conn| {
            conn.execute(
                "INSERT INTO test_runs
                   (attempt_id, edit_id, command, passed, failed, skipped, failed_names,
                    duration_ms, exit_code, raw_output, created_at, flaky, counts_known,
                    commit_sha)
                 VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    attempt_id,
                    command,
                    parsed.passed,
                    parsed.failed,
                    parsed.skipped,
                    names,
                    outcome.duration_ms,
                    outcome.exit_code,
                    // Raw output stays available: worktree failures are
                    // environmental far more often than they are real.
                    outcome.output,
                    now_ms(),
                    flaky as i64,
                    parsed.counts_known as i64,
                    commit_sha
                ],
            )?;
            Ok(conn.last_insert_rowid())
        })
        .map_err(|e| e.to_string())?;

    Ok(Some(run_id))
}
