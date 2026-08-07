//! `anchor serve` and `anchor split`.

use crate::mcp::{tools::AnchorTools, McpContext};
use crate::state::{now_ms, AppState};
use rusqlite::OptionalExtension;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

fn flag(args: &[String], name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    args.get(i + 1).cloned()
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

/// The same directory the desktop app uses, resolved without Tauri so the CLI
/// does not need a running app.
pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                PathBuf::from(h)
                    .join(".config")
            })
        })
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("dev.anchor.app")
}

fn open_core(project: &Path) -> anyhow::Result<Arc<AppState>> {
    if !project.join(".git").is_dir() {
        anyhow::bail!(
            "{} is not a git repository — Anchor needs git history to work",
            project.display()
        );
    }
    let dir = config_dir();
    std::fs::create_dir_all(&dir).ok();
    let state = AppState::new(dir);
    {
        let mut cfg = state.config.lock().map_err(|_| anyhow::anyhow!("config lock"))?;
        cfg.project_path = Some(project.to_string_lossy().to_string());
    }
    let info = crate::project::ProjectInfo::probe(project)?;
    {
        let mut p = state.project.lock().map_err(|_| anyhow::anyhow!("project lock"))?;
        *p = Some(info);
    }
    state.open_db_for(&project.to_path_buf())?;

    // Ingest before serving. An agent that connects to a freshly opened project
    // and asks for past failures must not get an empty answer just because no
    // one happened to open the desktop app first.
    let n = state.with_db_mut(|conn| crate::git::sync_history(conn, project))?;
    let _ = state.with_db(crate::db::rebuild_fts);
    state.refresh_edit_count();
    if n > 0 {
        eprintln!("anchor: indexed {n} edits from git history");
    }

    Ok(Arc::new(state))
}

/// Written by `serve` so the desktop app can show a connection indicator for a
/// process it did not start. Removed on clean exit.
fn heartbeat_path(project: &Path) -> PathBuf {
    project.join(".anchor").join("mcp-session.json")
}

fn write_heartbeat(project: &Path, client: Option<&str>) {
    let p = heartbeat_path(project);
    let body = serde_json::json!({
        "pid": std::process::id(),
        "updated_at": now_ms(),
        "client": client,
    });
    let _ = std::fs::write(p, body.to_string());
}

/* --------------------------------------------------------------- serve --- */

pub fn serve(args: &[String]) -> anyhow::Result<()> {
    let project = flag(args, "--project")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("--project <path> is required"))?;
    let project = crate::project::dunce_canonicalize(&project);

    let core = open_core(&project)?;

    // Clean up anything a crashed run left behind before accepting calls.
    let cleaned = crate::testing::cleanup_orphaned_worktrees(&project);
    if !cleaned.is_empty() {
        eprintln!("anchor: cleaned {} orphaned worktree(s): {}", cleaned.len(), cleaned.join(", "));
    }

    write_heartbeat(&project, None);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    rt.block_on(async move {
        {
            let mut m = core.mcp.lock().unwrap();
            m.running = true;
            m.started_at = Some(now_ms());
        }

        let ctx = Arc::new(McpContext { core: core.clone() });
        let tools = AnchorTools { ctx };

        // stdio: the client owns the pipe, so anything printed to stdout that
        // is not JSON-RPC corrupts the stream. All logging goes to stderr.
        eprintln!("anchor: MCP server ready on stdio for {}", project.display());

        use rmcp::ServiceExt;
        let service = tools.serve(rmcp::transport::stdio()).await?;
        service.waiting().await?;

        let _ = std::fs::remove_file(heartbeat_path(&project));
        Ok::<(), anyhow::Error>(())
    })?;

    Ok(())
}

/* ------------------------------------------------------------- context --- */

/// Preview or apply the CLAUDE.md block. `--apply` is the only path that
/// writes, and it still refuses unless the user enabled write-back.
pub fn context(args: &[String]) -> anyhow::Result<()> {
    let project = flag(args, "--project")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let project = crate::project::dunce_canonicalize(&project);
    let core = open_core(&project)?;

    let preview = core.with_db(|c| crate::context::preview(c, &project))?;

    if !has_flag(args, "--apply") {
        println!("--- generated block ---");
        println!("{}", preview.block);
        println!("--- CLAUDE.md exists: {} ---", preview.claude_md_exists);
        return Ok(());
    }

    if preview.block.is_empty() {
        anyhow::bail!("nothing to write — no failed attempts recorded yet");
    }
    let allow_create = has_flag(args, "--create");
    core.with_db(|c| crate::context::apply(c, &project, allow_create))?;
    println!("wrote CLAUDE.md");
    Ok(())
}

/* --------------------------------------------------------------- split --- */

fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    out.trim_matches('-').chars().take(40).collect()
}

fn git(root: &Path, args: &[&str]) -> anyhow::Result<String> {
    let out = crate::proc::command("git").current_dir(root).args(args).output()?;
    if !out.status.success() {
        anyhow::bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn split(args: &[String]) -> anyhow::Result<()> {
    let project = flag(args, "--project")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let project = crate::project::dunce_canonicalize(&project);
    let core = open_core(&project)?;

    if let Some(task_id) = flag(args, "--cleanup") {
        return cleanup(&core, &project, task_id.parse()?, has_flag(args, "--yes"));
    }

    let prompt = flag(args, "--prompt")
        .ok_or_else(|| anyhow::anyhow!("--prompt \"<task>\" is required"))?;
    let n: usize = flag(args, "--n").and_then(|v| v.parse().ok()).unwrap_or(3);
    if !(2..=6).contains(&n) {
        anyhow::bail!("--n must be between 2 and 6");
    }

    let slug = slugify(&prompt);
    let head = git(&project, &["rev-parse", "HEAD"])?;

    let task_id = core.with_db(|conn| {
        conn.execute(
            "INSERT INTO tasks (label, created_at) VALUES (?1, ?2)",
            rusqlite::params![prompt, now_ms()],
        )?;
        Ok(conn.last_insert_rowid())
    })?;

    let mut lanes = Vec::new();
    for i in 1..=n {
        let branch = format!("anchor/{slug}-{i}");
        // Fails loudly if the branch exists — silently reusing someone else's
        // branch would be much worse.
        git(&project, &["branch", &branch, &head])?;

        let attempt_id = core.with_db(|conn| {
            conn.execute(
                "INSERT INTO attempts (task_id, branch, session_id, created_at)
                 VALUES (?1, ?2, NULL, ?3)",
                rusqlite::params![task_id, branch, now_ms()],
            )?;
            Ok(conn.last_insert_rowid())
        })?;

        // One worktree per lane, so N agents can work simultaneously instead of
        // taking turns checking branches out in the one working tree.
        let dir = project.join(".anchor").join("lanes").join(format!("{slug}-{i}"));
        std::fs::create_dir_all(dir.parent().unwrap()).ok();
        if dir.exists() {
            let _ = git(&project, &["worktree", "remove", "--force", &dir.to_string_lossy()]);
        }
        git(&project, &["worktree", "add", &dir.to_string_lossy(), &branch])?;

        lanes.push((branch, attempt_id, dir));
    }

    println!("Task #{task_id}: {prompt}\n");
    println!("{n} lanes ready. Give Claude Code one of these, one per lane:\n");
    for (branch, attempt_id, dir) in &lanes {
        println!("  cd {}", dir.display());
        println!(
            "  → \"{prompt}\n     When done, call anchor_log_attempt with branch \\\"{branch}\\\",\n     then anchor_run_tests with branch \\\"{branch}\\\" and attempt_id {attempt_id},\n     and tell me the result in plain language.\"\n"
        );
    }
    println!("Anchor watches these branches and queues a test run when a commit lands.");
    println!("When every lane has a result, Compare opens automatically.\n");
    println!("Clean up losers after you decide:  anchor split --cleanup {task_id} --yes");

    Ok(())
}

fn cleanup(core: &Arc<AppState>, project: &Path, task_id: i64, confirmed: bool) -> anyhow::Result<()> {
    let chosen: Option<i64> = core.with_db(|conn| {
        Ok(conn
            .query_row(
                "SELECT chosen_attempt_id FROM decisions WHERE task_id = ?1
                 ORDER BY created_at DESC LIMIT 1",
                [task_id],
                |r| r.get(0),
            )
            .optional()?)
    })?;

    let Some(chosen) = chosen else {
        anyhow::bail!("no decision recorded for task {task_id} — choose a winner before cleaning up");
    };

    let losers: Vec<(i64, String)> = core.with_db(|conn| {
        let mut stmt =
            conn.prepare("SELECT id, branch FROM attempts WHERE task_id = ?1 AND id != ?2")?;
        let rows = stmt.query_map(rusqlite::params![task_id, chosen], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })?;

    if !confirmed {
        println!("Would delete {} branch(es):", losers.len());
        for (_, b) in &losers {
            println!("  {b}");
        }
        println!("\nNothing deleted. Re-run with --yes to confirm.");
        return Ok(());
    }

    for (_, branch) in &losers {
        let dir = project
            .join(".anchor")
            .join("lanes")
            .join(branch.rsplit('/').next().unwrap_or(branch));
        if dir.exists() {
            let _ = git(project, &["worktree", "remove", "--force", &dir.to_string_lossy()]);
        }
        match git(project, &["branch", "-D", branch]) {
            Ok(_) => println!("deleted {branch}"),
            Err(e) => eprintln!("could not delete {branch}: {e}"),
        }
    }
    let _ = git(project, &["worktree", "prune"]);
    Ok(())
}
