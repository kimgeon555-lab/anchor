use crate::state::now_ms;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

/// Two agent runs at the same task usually start from a near-identical prompt
/// within a short window. Both halves are heuristics, so the user can regroup.
const DEFAULT_WINDOW_MS: i64 = 2 * 60 * 60 * 1000;
const SIMILARITY: f64 = 0.6;

fn normalize(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() > 2)
        .map(|t| t.to_string())
        .collect()
}

fn similarity(a: &str, b: &str) -> f64 {
    let (ta, tb): (HashSet<String>, HashSet<String>) =
        (normalize(a).into_iter().collect(), normalize(b).into_iter().collect());
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count() as f64;
    let union = ta.union(&tb).count() as f64;
    inter / union
}

fn git(root: &Path, args: &[&str]) -> Option<std::process::Output> {
    crate::proc::command("git").current_dir(root).args(args).output().ok()
}

/// Creates an attempt row for every branch that has recorded work but no
/// attempt yet, then groups attempts into tasks.
pub fn group_attempts(conn: &mut Connection, root: &Path) -> anyhow::Result<usize> {
    // Branches known to git, plus any branch we have edits for.
    let mut branches: HashSet<String> = HashSet::new();
    if let Some(out) = git(root, &["for-each-ref", "--format=%(refname:short)", "refs/heads"]) {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let b = line.trim();
            if !b.is_empty() {
                branches.insert(b.to_string());
            }
        }
    }
    {
        let mut stmt = conn.prepare("SELECT DISTINCT branch FROM edits WHERE branch IS NOT NULL")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for b in rows.flatten() {
            branches.insert(b);
        }
    }

    let tx = conn.transaction()?;

    for b in &branches {
        let exists: Option<i64> = tx
            .query_row("SELECT id FROM attempts WHERE branch = ?1", [b], |r| r.get(0))
            .optional()?;
        if exists.is_some() {
            continue;
        }
        let session_id: Option<i64> = tx
            .query_row(
                "SELECT id FROM sessions WHERE branch = ?1 ORDER BY started_at ASC LIMIT 1",
                [b],
                |r| r.get(0),
            )
            .optional()?;
        let created: Option<i64> = tx
            .query_row(
                "SELECT MIN(created_at) FROM edits WHERE branch = ?1",
                [b],
                |r| r.get(0),
            )
            .optional()?
            .flatten();

        tx.execute(
            "INSERT INTO attempts (task_id, branch, session_id, created_at)
             VALUES (NULL, ?1, ?2, ?3)",
            params![b, session_id, created.unwrap_or_else(now_ms)],
        )?;
    }

    // Seed prompt per ungrouped attempt: the first prompt of its session.
    let mut stmt = tx.prepare(
        "SELECT a.id, a.created_at,
                COALESCE((SELECT p.text FROM prompts p
                          WHERE p.session_id = a.session_id
                          ORDER BY p.sequence ASC LIMIT 1), '')
         FROM attempts a WHERE a.task_id IS NULL",
    )?;
    let pending: Vec<(i64, i64, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let mut grouped = 0usize;
    let mut used: HashSet<i64> = HashSet::new();

    for i in 0..pending.len() {
        let (id_a, ts_a, text_a) = &pending[i];
        if used.contains(id_a) || text_a.trim().is_empty() {
            continue;
        }

        let mut members = vec![*id_a];
        for candidate in pending.iter().skip(i + 1) {
            let (id_b, ts_b, text_b) = candidate;
            if used.contains(id_b) || text_b.trim().is_empty() {
                continue;
            }
            if (ts_a - ts_b).abs() <= DEFAULT_WINDOW_MS
                && similarity(text_a, text_b) >= SIMILARITY
            {
                members.push(*id_b);
            }
        }

        // A task needs at least two attempts to be worth comparing.
        if members.len() < 2 {
            continue;
        }

        let label: String = text_a.lines().next().unwrap_or(text_a).chars().take(120).collect();
        tx.execute(
            "INSERT INTO tasks (label, created_at) VALUES (?1, ?2)",
            params![label, ts_a],
        )?;
        let task_id = tx.last_insert_rowid();

        for m in &members {
            tx.execute("UPDATE attempts SET task_id = ?1 WHERE id = ?2", params![task_id, m])?;
            used.insert(*m);
        }
        grouped += 1;
    }

    tx.commit()?;
    Ok(grouped)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeResult {
    pub ok: bool,
    pub message: String,
    pub conflicted: bool,
}

/// Merges an attempt's branch into the current branch. On any conflict the
/// merge is aborted and the working tree is left exactly as it was. Other
/// branches are never deleted — that is the user's call.
pub fn merge_attempt(
    conn: &Connection,
    root: &Path,
    attempt_id: i64,
    note: Option<String>,
) -> anyhow::Result<MergeResult> {
    let (branch, task_id): (String, Option<i64>) = conn.query_row(
        "SELECT branch, task_id FROM attempts WHERE id = ?1",
        [attempt_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    // Refuse to merge into a dirty tree: a failed merge must be recoverable.
    if let Some(out) = git(root, &["status", "--porcelain"]) {
        let dirty = String::from_utf8_lossy(&out.stdout);
        if !dirty.trim().is_empty() {
            return Ok(MergeResult {
                ok: false,
                conflicted: false,
                message: "working tree has uncommitted changes — commit or stash them first"
                    .into(),
            });
        }
    }

    let out = git(root, &["merge", "--no-ff", &branch]);
    let Some(out) = out else {
        return Ok(MergeResult {
            ok: false,
            conflicted: false,
            message: "could not run git — is it on PATH?".into(),
        });
    };

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        let conflicted = stdout.contains("CONFLICT") || stderr.contains("CONFLICT");
        if conflicted {
            git(root, &["merge", "--abort"]);
        }
        return Ok(MergeResult {
            ok: false,
            conflicted,
            message: if conflicted {
                format!("{branch} conflicts with the current branch — merge aborted, nothing changed")
            } else {
                format!("merge failed: {}", stderr.trim())
            },
        });
    }

    conn.execute(
        "INSERT INTO decisions (task_id, chosen_attempt_id, note, created_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![task_id, attempt_id, note, now_ms()],
    )?;

    Ok(MergeResult {
        ok: true,
        conflicted: false,
        message: format!("merged {branch}"),
    })
}
