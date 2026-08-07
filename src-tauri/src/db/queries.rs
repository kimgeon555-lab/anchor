use super::models::*;
use rusqlite::{Connection, OptionalExtension, Row};
use std::collections::HashMap;

fn json_names(raw: Option<String>) -> Vec<String> {
    raw.and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

/// Joins each edit to its most recent test run so the timeline dots carry a
/// real verdict instead of the UI guessing one.
const EDIT_SELECT: &str = "
SELECT e.id, e.prompt_id, e.session_id, e.file_path, e.diff, e.lines_added,
       e.lines_removed, e.commit_sha, e.branch, e.created_at,
       e.correlation_confidence,
       tr.failed, tr.flaky, tr.counts_known, tr.exit_code
FROM edits e
LEFT JOIN test_runs tr ON tr.id = (
  SELECT id FROM test_runs WHERE edit_id = e.id ORDER BY created_at DESC LIMIT 1
)";

fn map_edit(r: &Row) -> rusqlite::Result<Edit> {
    let failed: Option<i64> = r.get(11)?;
    let status = match failed {
        Some(f) => status_of(
            f,
            r.get::<_, Option<i64>>(12)?.unwrap_or(0) != 0,
            r.get::<_, Option<i64>>(13)?.unwrap_or(1) != 0,
            r.get::<_, Option<i64>>(14)?.unwrap_or(0),
        ),
        None => Status::Neutral,
    };

    Ok(Edit {
        id: r.get(0)?,
        prompt_id: r.get(1)?,
        session_id: r.get(2)?,
        file_path: r.get(3)?,
        diff: r.get(4)?,
        lines_added: r.get(5)?,
        lines_removed: r.get(6)?,
        commit_sha: r.get(7)?,
        branch: r.get(8)?,
        created_at: r.get(9)?,
        correlation_confidence: r.get(10)?,
        status,
    })
}

const RUN_COLS: &str = "id, attempt_id, edit_id, command, passed, failed, skipped, \
     failed_names, duration_ms, exit_code, raw_output, created_at, flaky, counts_known";

fn map_run(r: &Row) -> rusqlite::Result<TestRun> {
    Ok(TestRun {
        id: r.get(0)?,
        attempt_id: r.get(1)?,
        edit_id: r.get(2)?,
        command: r.get(3)?,
        passed: r.get(4)?,
        failed: r.get(5)?,
        skipped: r.get(6)?,
        failed_names: json_names(r.get(7)?),
        duration_ms: r.get(8)?,
        exit_code: r.get(9)?,
        raw_output: r.get(10)?,
        created_at: r.get(11)?,
        flaky: r.get::<_, i64>(12)? != 0,
        counts_known: r.get::<_, i64>(13)? != 0,
    })
}

pub fn status_of(failed: i64, flaky: bool, counts_known: bool, exit_code: i64) -> Status {
    if flaky {
        Status::Flaky
    } else if !counts_known {
        // Exit code is all we have. Never invent counts.
        if exit_code == 0 {
            Status::Pass
        } else {
            Status::Fail
        }
    } else if failed > 0 {
        Status::Fail
    } else {
        Status::Pass
    }
}

/// A file's status comes from the most recent test run that covers it, reached
/// either directly (`test_runs.edit_id`) or through the attempt's session.
/// An attempt is a whole branch, so this is an association, not a claim that
/// the run exercised only this file.
pub fn latest_status_per_file(conn: &Connection) -> anyhow::Result<HashMap<String, Status>> {
    let sql = "
      WITH file_runs AS (
        SELECT e.file_path AS path, tr.created_at AS ts, tr.failed AS failed,
               tr.flaky AS flaky, tr.counts_known AS ck, tr.exit_code AS code
        FROM test_runs tr
        JOIN edits e ON e.id = tr.edit_id
        UNION ALL
        SELECT e.file_path, tr.created_at, tr.failed, tr.flaky, tr.counts_known, tr.exit_code
        FROM test_runs tr
        JOIN attempts a ON a.id = tr.attempt_id
        JOIN edits e ON e.session_id = a.session_id
      ),
      latest AS (SELECT path, MAX(ts) AS ts FROM file_runs GROUP BY path)
      SELECT fr.path, fr.failed, fr.flaky, fr.ck, fr.code
      FROM file_runs fr
      JOIN latest l ON l.path = fr.path AND l.ts = fr.ts
      GROUP BY fr.path";

    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)? != 0,
            r.get::<_, i64>(3)? != 0,
            r.get::<_, i64>(4)?,
        ))
    })?;

    let mut out = HashMap::new();
    for row in rows {
        let (path, failed, flaky, ck, code) = row?;
        out.insert(path, status_of(failed, flaky, ck, code));
    }
    Ok(out)
}

pub fn get_files(conn: &Connection) -> anyhow::Result<Vec<FileEntry>> {
    let statuses = latest_status_per_file(conn)?;

    let mut stmt = conn.prepare(
        "SELECT file_path, COUNT(*) AS n, MAX(created_at) AS last
         FROM edits GROUP BY file_path ORDER BY last DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(FileEntry {
            path: r.get(0)?,
            edit_count: r.get(1)?,
            last_edit_ms: r.get(2)?,
            status: Status::Neutral,
        })
    })?;

    let mut out = Vec::new();
    for row in rows {
        let mut f = row?;
        f.status = *statuses.get(&f.path).unwrap_or(&Status::Neutral);
        out.push(f);
    }
    Ok(out)
}

pub fn get_edits_for_file(conn: &Connection, path: &str) -> anyhow::Result<Vec<Edit>> {
    let sql = format!("{EDIT_SELECT} WHERE e.file_path = ?1 ORDER BY e.created_at ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([path], map_edit)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_edit(conn: &Connection, id: i64) -> anyhow::Result<Option<Edit>> {
    let sql = format!("{EDIT_SELECT} WHERE e.id = ?1");
    Ok(conn.query_row(&sql, [id], map_edit).optional()?)
}

pub fn get_prompt(conn: &Connection, id: i64) -> anyhow::Result<Option<Prompt>> {
    Ok(conn
        .query_row(
            "SELECT id, session_id, text, created_at, sequence FROM prompts WHERE id = ?1",
            [id],
            |r| {
                Ok(Prompt {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    text: r.get(2)?,
                    created_at: r.get(3)?,
                    sequence: r.get(4)?,
                })
            },
        )
        .optional()?)
}

pub fn get_session(conn: &Connection, id: i64) -> anyhow::Result<Option<Session>> {
    Ok(conn
        .query_row(
            "SELECT id, agent, external_id, started_at, ended_at, branch FROM sessions WHERE id = ?1",
            [id],
            |r| {
                Ok(Session {
                    id: r.get(0)?,
                    agent: r.get(1)?,
                    external_id: r.get(2)?,
                    started_at: r.get(3)?,
                    ended_at: r.get(4)?,
                    branch: r.get(5)?,
                })
            },
        )
        .optional()?)
}

pub fn get_test_run_for_edit(conn: &Connection, edit_id: i64) -> anyhow::Result<Option<TestRun>> {
    let sql = format!(
        "SELECT {RUN_COLS} FROM test_runs WHERE edit_id = ?1 ORDER BY created_at DESC LIMIT 1"
    );
    Ok(conn.query_row(&sql, [edit_id], map_run).optional()?)
}

pub fn get_test_run_for_attempt(
    conn: &Connection,
    attempt_id: i64,
) -> anyhow::Result<Option<TestRun>> {
    let sql = format!(
        "SELECT {RUN_COLS} FROM test_runs WHERE attempt_id = ?1 ORDER BY created_at DESC LIMIT 1"
    );
    Ok(conn.query_row(&sql, [attempt_id], map_run).optional()?)
}

pub fn get_edit_detail(conn: &Connection, edit_id: i64) -> anyhow::Result<Option<EditDetail>> {
    let Some(edit) = get_edit(conn, edit_id)? else {
        return Ok(None);
    };
    let prompt = match edit.prompt_id {
        Some(p) => get_prompt(conn, p)?,
        None => None,
    };
    let session = match edit.session_id {
        Some(s) => get_session(conn, s)?,
        None => None,
    };
    let test_run = get_test_run_for_edit(conn, edit_id)?;
    Ok(Some(EditDetail {
        edit,
        prompt,
        session,
        test_run,
    }))
}

pub fn get_tasks(conn: &Connection) -> anyhow::Result<Vec<Task>> {
    let mut stmt =
        conn.prepare("SELECT id, label, created_at FROM tasks ORDER BY created_at DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok(Task {
            id: r.get(0)?,
            label: r.get(1)?,
            created_at: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn map_attempt(r: &Row) -> rusqlite::Result<Attempt> {
    Ok(Attempt {
        id: r.get(0)?,
        task_id: r.get(1)?,
        branch: r.get(2)?,
        session_id: r.get(3)?,
        created_at: r.get(4)?,
    })
}

pub fn get_attempts_for_task(conn: &Connection, task_id: i64) -> anyhow::Result<Vec<Attempt>> {
    let mut stmt = conn.prepare(
        "SELECT id, task_id, branch, session_id, created_at FROM attempts
         WHERE task_id = ?1 ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map([task_id], map_attempt)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_attempt(conn: &Connection, id: i64) -> anyhow::Result<Option<Attempt>> {
    Ok(conn
        .query_row(
            "SELECT id, task_id, branch, session_id, created_at FROM attempts WHERE id = ?1",
            [id],
            map_attempt,
        )
        .optional()?)
}

/// The one-line summary that reveals an attempt which quietly rewrote half the
/// codebase.
pub fn get_attempt_detail(conn: &Connection, id: i64) -> anyhow::Result<Option<AttemptDetail>> {
    let Some(attempt) = get_attempt(conn, id)? else {
        return Ok(None);
    };
    let test_run = get_test_run_for_attempt(conn, id)?;

    let (files_touched, lines_added, lines_removed) = conn.query_row(
        "SELECT COUNT(DISTINCT file_path), COALESCE(SUM(lines_added), 0),
                COALESCE(SUM(lines_removed), 0)
         FROM edits WHERE branch = ?1",
        [&attempt.branch],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)),
    )?;

    let mut stmt = conn.prepare(
        "SELECT diff FROM edits WHERE branch = ?1 ORDER BY created_at ASC, file_path ASC",
    )?;
    let diffs: Vec<String> = stmt
        .query_map([&attempt.branch], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Some(AttemptDetail {
        attempt,
        test_run,
        files_touched,
        lines_added,
        lines_removed,
        diff: diffs.join("\n"),
    }))
}

pub fn count_edits(conn: &Connection) -> anyhow::Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM edits", [], |r| r.get(0))?)
}
