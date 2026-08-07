//! The five tools. Read the boundary list in `mcp/mod.rs` before adding one.

use super::{truncate_for_agent, McpContext};
use crate::state::now_ms;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{ServerCapabilities, ServerInfo};
use rmcp::{schemars, tool, tool_handler, tool_router, ServerHandler};
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub struct RunTestsParams {
    /// Branch to test. Must already exist.
    pub branch: String,
    /// Optional attempt id to attach the result to.
    #[serde(default)]
    pub attempt_id: Option<i64>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub struct PastFailuresParams {
    /// Path relative to the project root.
    pub file_path: String,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub struct LogAttemptParams {
    pub branch: String,
    pub prompt: String,
    #[serde(default)]
    pub task_label: Option<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub struct CompareParams {
    pub task_id: i64,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub struct DecisionParams {
    pub task_id: i64,
    pub chosen_attempt_id: i64,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Serialize)]
struct RunTestsResult {
    passed: i64,
    failed: i64,
    skipped: i64,
    failed_names: Vec<String>,
    duration_ms: i64,
    exit_code: i64,
    counts_known: bool,
    flaky: bool,
    truncated_output: String,
    /// The actionable explanation, when Anchor could work out what went wrong.
    /// The agent needs this as much as the UI does — otherwise it reports "the
    /// tests failed" when the real answer is "your worktree has no deps".
    #[serde(skip_serializing_if = "Option::is_none")]
    diagnosis: Option<String>,
}

#[derive(Clone)]
pub struct AnchorTools {
    pub ctx: Arc<McpContext>,
}

fn json<T: Serialize>(v: &T) -> String {
    serde_json::to_string_pretty(v).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"))
}

#[tool_router]
impl AnchorTools {
    /// Runs the project's configured test suite against a branch in an
    /// isolated worktree. The command is never taken from the caller — see the
    /// note in the v2 audit: an agent-supplied command string is an RCE hole,
    /// so this tool always uses what the user configured in Anchor.
    #[tool(
        description = "Run this project's test suite against a git branch in an isolated worktree and return the parsed result. Uses the test command configured in Anchor; the caller cannot supply one."
    )]
    async fn anchor_run_tests(&self, Parameters(p): Parameters<RunTestsParams>) -> String {
        let started = Instant::now();
        let args = json(&serde_json::json!({ "branch": p.branch, "attempt_id": p.attempt_id }));

        let out = self.run_tests_inner(&p).await;
        let ok = !out.starts_with("error:");
        self.ctx.log_call(
            "anchor_run_tests",
            &args,
            &out,
            ok,
            started.elapsed().as_millis() as i64,
        );
        out
    }

    #[tool(
        description = "Recent failed attempts that touched a file, with the prompt that caused each and which tests broke. Call this before rewriting a file to avoid repeating an approach that already failed."
    )]
    fn anchor_get_past_failures(&self, Parameters(p): Parameters<PastFailuresParams>) -> String {
        let started = Instant::now();
        let args = json(&serde_json::json!({ "file_path": p.file_path, "limit": p.limit }));
        let out = self.past_failures_inner(&p);
        self.ctx.log_call(
            "anchor_get_past_failures",
            &args,
            &out,
            !out.starts_with("error:"),
            started.elapsed().as_millis() as i64,
        );
        out
    }

    #[tool(
        description = "Register an attempt at a task on a branch, so Anchor can group several attempts together and compare them."
    )]
    fn anchor_log_attempt(&self, Parameters(p): Parameters<LogAttemptParams>) -> String {
        let started = Instant::now();
        let args = json(&serde_json::json!({ "branch": p.branch, "task_label": p.task_label }));
        let out = self.log_attempt_inner(&p);
        self.ctx.log_call(
            "anchor_log_attempt",
            &args,
            &out,
            !out.starts_with("error:"),
            started.elapsed().as_millis() as i64,
        );
        out
    }

    #[tool(
        description = "Every attempt in a task with its test verdict and a one-line diff summary, so you can recommend a winner."
    )]
    fn anchor_compare_attempts(&self, Parameters(p): Parameters<CompareParams>) -> String {
        let started = Instant::now();
        let args = json(&serde_json::json!({ "task_id": p.task_id }));
        let out = self.compare_inner(&p);
        self.ctx.log_call(
            "anchor_compare_attempts",
            &args,
            &out,
            !out.starts_with("error:"),
            started.elapsed().as_millis() as i64,
        );
        out
    }

    /// Records which attempt won. Deliberately does NOT merge: merging writes
    /// to the user's repository and stays a human action.
    #[tool(
        description = "Record which attempt was chosen for a task. This only writes a decision record — it does NOT merge, commit, or delete anything. Ask the user to confirm in chat before merging, then merge with ordinary git."
    )]
    fn anchor_record_decision(&self, Parameters(p): Parameters<DecisionParams>) -> String {
        let started = Instant::now();
        let args = json(&serde_json::json!({
            "task_id": p.task_id, "chosen_attempt_id": p.chosen_attempt_id
        }));
        let out = self.decision_inner(&p);
        self.ctx.log_call(
            "anchor_record_decision",
            &args,
            &out,
            !out.starts_with("error:"),
            started.elapsed().as_millis() as i64,
        );
        out
    }
}

impl AnchorTools {
    async fn run_tests_inner(&self, p: &RunTestsParams) -> String {
        if let Err(e) = self.ctx.check_enabled() {
            return format!("error: {e}");
        }
        let root = match self.ctx.project_root() {
            Ok(r) => r,
            Err(e) => return format!("error: {e}"),
        };

        // The command comes from the user's settings, never from the caller.
        let (configured, detected, whitelist) = {
            let cfg = match self.ctx.core.config.lock() {
                Ok(c) => c,
                Err(_) => return "error: settings unavailable".into(),
            };
            (
                cfg.test_command.clone(),
                crate::testing::detect::detect(&root),
                cfg.approved_commands.clone(),
            )
        };
        let Some(command) = configured.clone().or(detected.clone()) else {
            return "error: no test command is configured in Anchor — set one in Settings → Test command".into();
        };
        if !crate::testing::command_is_approved(
            &command,
            configured.as_deref(),
            detected.as_deref(),
            &whitelist,
        ) {
            return "error: the configured test command is not on the approved list".into();
        }

        let job = match crate::testing::start_job(
            self.ctx.core.clone(),
            p.branch.clone(),
            p.attempt_id,
        ) {
            Ok(id) => id,
            Err(e) => return format!("error: {e}"),
        };

        // Wait for the job, so the agent gets a result rather than a job id.
        let timeout = {
            let secs = self
                .ctx
                .core
                .config
                .lock()
                .map(|c| c.test_timeout_secs)
                .unwrap_or(300);
            Duration::from_secs(secs as u64 + 60)
        };
        let started = Instant::now();
        let mut diagnosis: Option<String> = None;
        let run_id = loop {
            if started.elapsed() > timeout {
                return "error: timed out waiting for the test run".into();
            }
            let j = self.ctx.core.runner.list().into_iter().find(|j| j.id == job);
            match j {
                Some(j) if j.state == crate::testing::JobState::Done => {
                    diagnosis = j.message.clone();
                    break j.test_run_id;
                }
                Some(j) if j.state == crate::testing::JobState::Cancelled => {
                    return "error: the test run was cancelled".into()
                }
                Some(j) if j.state == crate::testing::JobState::Error => {
                    return format!("error: {}", j.message.unwrap_or_else(|| "test run failed".into()))
                }
                _ => {}
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        };

        let Some(run_id) = run_id else {
            return "error: the test run produced no result".into();
        };

        let res = self.ctx.core.with_db(|conn| {
            let r = conn.query_row(
                "SELECT passed, failed, skipped, failed_names, duration_ms, exit_code,
                        counts_known, flaky, COALESCE(raw_output, '')
                 FROM test_runs WHERE id = ?1",
                [run_id],
                |r| {
                    Ok(RunTestsResult {
                        passed: r.get(0)?,
                        failed: r.get(1)?,
                        skipped: r.get(2)?,
                        failed_names: serde_json::from_str(&r.get::<_, String>(3)?)
                            .unwrap_or_default(),
                        duration_ms: r.get(4)?,
                        exit_code: r.get(5)?,
                        counts_known: r.get::<_, i64>(6)? != 0,
                        flaky: r.get::<_, i64>(7)? != 0,
                        truncated_output: truncate_for_agent(&r.get::<_, String>(8)?),
                        diagnosis: None,
                    })
                },
            )?;
            Ok(r)
        });

        match res {
            Ok(mut r) => {
                r.diagnosis = diagnosis;
                json(&r)
            }
            Err(e) => format!("error: {e}"),
        }
    }

    fn past_failures_inner(&self, p: &PastFailuresParams) -> String {
        if let Err(e) = self.ctx.check_enabled() {
            return format!("error: {e}");
        }
        let root = match self.ctx.project_root() {
            Ok(r) => r,
            Err(e) => return format!("error: {e}"),
        };
        let rel = match super::resolve_in_project(&root, &p.file_path) {
            Ok(r) => r,
            Err(e) => return format!("error: {e}"),
        };
        let limit = p.limit.unwrap_or(5).clamp(1, 25);

        let out = self.ctx.core.with_db(|conn| {
            let mut stmt = conn.prepare(
                "SELECT COALESCE(pr.text, ''), COALESCE(tr.failed_names, '[]'),
                        tr.passed, tr.failed, tr.created_at
                 FROM test_runs tr
                 JOIN attempts a ON a.id = tr.attempt_id
                 JOIN edits e ON e.branch = a.branch
                 LEFT JOIN prompts pr ON pr.id = e.prompt_id
                 WHERE e.file_path = ?1 AND tr.failed > 0 AND tr.counts_known = 1
                 GROUP BY tr.id
                 ORDER BY tr.created_at DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(rusqlite::params![rel, limit], |r| {
                let names: Vec<String> =
                    serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or_default();
                Ok(serde_json::json!({
                    "prompt": r.get::<_, String>(0)?,
                    "what_broke": if names.is_empty() {
                        format!("{} test(s) failed", r.get::<_, i64>(3)?)
                    } else {
                        format!("broke {}", names.join(", "))
                    },
                    "failed_test_names": names,
                    "when": r.get::<_, i64>(4)?,
                }))
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        });

        match out {
            Ok(v) if v.is_empty() => {
                format!("No recorded failures for {rel}. Nothing has been tried and failed here yet.")
            }
            Ok(v) => json(&v),
            Err(e) => format!("error: {e}"),
        }
    }

    fn log_attempt_inner(&self, p: &LogAttemptParams) -> String {
        if let Err(e) = self.ctx.check_enabled() {
            return format!("error: {e}");
        }
        let label = p
            .task_label
            .clone()
            .unwrap_or_else(|| p.prompt.lines().next().unwrap_or("task").chars().take(120).collect());

        let out = self.ctx.core.with_db(|conn| {
            // Reuse an existing task with the same label so repeated attempts
            // at one job land together.
            let task_id: i64 = match conn
                .query_row("SELECT id FROM tasks WHERE label = ?1", [&label], |r| r.get(0))
                .optional()?
            {
                Some(id) => id,
                None => {
                    conn.execute(
                        "INSERT INTO tasks (label, created_at) VALUES (?1, ?2)",
                        rusqlite::params![label, now_ms()],
                    )?;
                    conn.last_insert_rowid()
                }
            };

            let existing: Option<i64> = conn
                .query_row("SELECT id FROM attempts WHERE branch = ?1", [&p.branch], |r| r.get(0))
                .optional()?;
            let attempt_id = match existing {
                Some(id) => {
                    conn.execute("UPDATE attempts SET task_id = ?1 WHERE id = ?2", rusqlite::params![task_id, id])?;
                    id
                }
                None => {
                    conn.execute(
                        "INSERT INTO attempts (task_id, branch, session_id, created_at)
                         VALUES (?1, ?2, NULL, ?3)",
                        rusqlite::params![task_id, p.branch, now_ms()],
                    )?;
                    conn.last_insert_rowid()
                }
            };
            Ok(serde_json::json!({ "attempt_id": attempt_id, "task_id": task_id }))
        });

        match out {
            Ok(v) => json(&v),
            Err(e) => format!("error: {e}"),
        }
    }

    fn compare_inner(&self, p: &CompareParams) -> String {
        if let Err(e) = self.ctx.check_enabled() {
            return format!("error: {e}");
        }
        let out = self.ctx.core.with_db(|conn| {
            let mut stmt = conn.prepare(
                "SELECT a.id, a.branch,
                        (SELECT COUNT(DISTINCT file_path) FROM edits WHERE branch = a.branch),
                        (SELECT COALESCE(SUM(lines_added), 0) FROM edits WHERE branch = a.branch),
                        (SELECT COALESCE(SUM(lines_removed), 0) FROM edits WHERE branch = a.branch),
                        tr.passed, tr.failed, tr.skipped, tr.failed_names,
                        tr.counts_known, tr.flaky
                 FROM attempts a
                 LEFT JOIN test_runs tr ON tr.id = (
                   SELECT id FROM test_runs WHERE attempt_id = a.id
                   ORDER BY created_at DESC LIMIT 1)
                 WHERE a.task_id = ?1
                 ORDER BY a.created_at ASC",
            )?;
            let rows = stmt.query_map([p.task_id], |r| {
                let passed: Option<i64> = r.get(5)?;
                let failed: Option<i64> = r.get(6)?;
                let names: Vec<String> = r
                    .get::<_, Option<String>>(8)?
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_default();
                let verdict = match (passed, failed, r.get::<_, Option<i64>>(9)?) {
                    (_, _, Some(0)) => "counts unknown".to_string(),
                    (Some(pa), Some(fa), _) if fa == 0 => format!("{pa}/{} passed", pa + fa),
                    (Some(pa), Some(fa), _) => format!("{pa}/{} passed, broke {}", pa + fa, names.join(", ")),
                    _ => "not tested yet".to_string(),
                };
                Ok(serde_json::json!({
                    "attempt_id": r.get::<_, i64>(0)?,
                    "branch": r.get::<_, String>(1)?,
                    "files_touched": r.get::<_, i64>(2)?,
                    "lines_added": r.get::<_, i64>(3)?,
                    "lines_removed": r.get::<_, i64>(4)?,
                    "verdict": verdict,
                    "passed": passed, "failed": failed, "skipped": r.get::<_, Option<i64>>(7)?,
                    "failed_test_names": names,
                    "flaky": r.get::<_, Option<i64>>(10)?.unwrap_or(0) != 0,
                }))
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        });

        match out {
            Ok(v) if v.is_empty() => "error: no attempts found for that task_id".into(),
            Ok(v) => json(&v),
            Err(e) => format!("error: {e}"),
        }
    }

    fn decision_inner(&self, p: &DecisionParams) -> String {
        if let Err(e) = self.ctx.check_enabled() {
            return format!("error: {e}");
        }
        let out = self.ctx.core.with_db(|conn| {
            conn.execute(
                "INSERT INTO decisions (task_id, chosen_attempt_id, note, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![p.task_id, p.chosen_attempt_id, p.note, now_ms()],
            )?;
            Ok(conn.last_insert_rowid())
        });

        match out {
            Ok(id) => json(&serde_json::json!({
                "decision_id": id,
                "merged": false,
                "note": "Decision recorded. Anchor does not merge — ask the user to confirm in chat, then merge with ordinary git."
            })),
            Err(e) => format!("error: {e}"),
        }
    }
}

#[tool_handler(name = "anchor", version = "2.0.0")]
impl ServerHandler for AnchorTools {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
    }
}
