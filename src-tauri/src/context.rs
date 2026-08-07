use rusqlite::Connection;
use serde::Serialize;
use std::path::Path;

pub const START: &str = "<!-- anchor:start — generated, do not edit by hand -->";
pub const END: &str = "<!-- anchor:end -->";
const HEADING: &str = "## Past attempts on this codebase";

/// Behavioural guidance for the agent. A tool result that the agent never
/// speaks aloud is invisible to the user, so this asks for it explicitly.
/// It ships inside the same human-approved block — Anchor still never writes
/// to CLAUDE.md on its own.
const AGENT_GUIDANCE: &str = "\
## Using Anchor's tools

When calling anchor_run_tests, always summarize the result back to the user in plain
language immediately after the call returns — pass/fail counts and what broke, in a
sentence or two, not just the raw tool output. When multiple attempts in the same task
have all reported results, present a short comparison (e.g. \"Attempt 1: 8/10, broke
test_streaks. Attempt 2: 10/10. Attempt 3: 9/10.\") and state a recommendation. Do not
merge, commit, or discard any branch without the user explicitly confirming in chat
which one to use.";

/// Beyond this the block stops helping and starts crowding the context.
const MAX_LINES: usize = 15;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextPreview {
    pub claude_md_exists: bool,
    pub before: String,
    pub after: String,
    pub block: String,
}

/// Template-based and entirely local. It states what was attempted and what
/// broke — it does not claim to teach the model anything.
pub fn build_block(conn: &Connection) -> anyhow::Result<String> {
    let mut stmt = conn.prepare(
        "SELECT t.label, a.branch, tr.failed_names, tr.passed, tr.failed, tr.created_at,
                (SELECT e.file_path FROM edits e
                 WHERE e.branch = a.branch
                 GROUP BY e.file_path ORDER BY COUNT(*) DESC LIMIT 1)
         FROM test_runs tr
         JOIN attempts a ON a.id = tr.attempt_id
         LEFT JOIN tasks t ON t.id = a.task_id
         WHERE tr.failed > 0 AND tr.counts_known = 1 AND tr.flaky = 0
         ORDER BY tr.created_at DESC
         LIMIT 60",
    )?;

    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, Option<String>>(0)?.unwrap_or_default(),
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            r.get::<_, i64>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, Option<String>>(6)?,
        ))
    })?;

    let mut lines: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    for row in rows.flatten() {
        let (label, branch, names_json, _passed, failed, file) = row;
        let names: Vec<String> = serde_json::from_str(&names_json).unwrap_or_default();
        let broke = if names.is_empty() {
            format!("{failed} test{} failed", if failed == 1 { "" } else { "s" })
        } else {
            format!("broke {}", names.join(", "))
        };

        let subject = file.unwrap_or_else(|| branch.clone());
        // One line per file: repeats of the same file crowd out other lessons.
        if seen.contains(&subject) {
            continue;
        }
        seen.push(subject.clone());

        let what = if label.trim().is_empty() {
            format!("an attempt on {branch}")
        } else {
            format!("an attempt to {}", label.trim())
        };
        lines.push(format!("- {subject} — {what} {broke}."));

        if lines.len() >= MAX_LINES {
            break;
        }
    }

    // The guidance is worth writing even with no failures yet — it is what
    // makes split-test results visible in chat rather than buried in tool output.
    if lines.is_empty() {
        return Ok(format!("{START}\n{AGENT_GUIDANCE}\n{END}"));
    }

    Ok(format!(
        "{START}\n{AGENT_GUIDANCE}\n\n{HEADING}\n{}\n{END}",
        lines.join("\n")
    ))
}

/// Replaces only the delimited region. Everything the user wrote by hand is
/// preserved byte for byte.
pub fn splice(existing: &str, block: &str) -> String {
    let (Some(s), Some(e)) = (existing.find(START), existing.find(END)) else {
        if existing.trim().is_empty() {
            return format!("{block}\n");
        }
        let sep = if existing.ends_with('\n') { "\n" } else { "\n\n" };
        return format!("{existing}{sep}{block}\n");
    };

    if e < s {
        // Delimiters out of order: leave the file alone rather than guess.
        return existing.to_string();
    }
    let end_of_end = e + END.len();
    format!("{}{}{}", &existing[..s], block, &existing[end_of_end..])
}

pub fn preview(conn: &Connection, root: &Path) -> anyhow::Result<ContextPreview> {
    let path = root.join("CLAUDE.md");
    let exists = path.is_file();
    let before = if exists {
        std::fs::read_to_string(&path).unwrap_or_default()
    } else {
        String::new()
    };
    let block = build_block(conn)?;
    let after = if block.is_empty() {
        before.clone()
    } else {
        splice(&before, &block)
    };

    Ok(ContextPreview {
        claude_md_exists: exists,
        before,
        after,
        block,
    })
}

pub fn apply(conn: &Connection, root: &Path, allow_create: bool) -> anyhow::Result<()> {
    let p = preview(conn, root)?;
    if p.block.is_empty() {
        anyhow::bail!("nothing to write — no failed attempts recorded yet");
    }
    if !p.claude_md_exists && !allow_create {
        anyhow::bail!("CLAUDE.md does not exist — confirm creation first");
    }
    std::fs::write(root.join("CLAUDE.md"), p.after)?;
    Ok(())
}
