pub mod models;
pub mod queries;
pub mod search;
pub mod seed;

use rusqlite::Connection;
use std::path::Path;

/// Schema v1 — section 4 of the brief, plus two documented additions:
///   * `edits.correlation_confidence` — Phase 3 requires storing how sure we
///     are that a prompt caused an edit. Timestamp matching is a heuristic.
///   * `test_runs.flaky` / `counts_known` — Phase 5 needs a third result state
///     and a way to say "exit code only, counts unknown" without faking zeros.
/// `tasks` is created before `attempts` so the foreign key resolves cleanly.
const M1: &str = r#"
CREATE TABLE sessions (
  id INTEGER PRIMARY KEY,
  agent TEXT NOT NULL,
  external_id TEXT UNIQUE,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,
  branch TEXT
);

CREATE TABLE prompts (
  id INTEGER PRIMARY KEY,
  session_id INTEGER NOT NULL REFERENCES sessions(id),
  text TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  sequence INTEGER NOT NULL,
  -- The agent's own record id. Lets a recorded tool call be traced back to
  -- the prompt that caused it, and makes re-ingestion idempotent.
  external_uuid TEXT UNIQUE
);

CREATE TABLE tasks (
  id INTEGER PRIMARY KEY,
  label TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE edits (
  id INTEGER PRIMARY KEY,
  prompt_id INTEGER REFERENCES prompts(id),
  session_id INTEGER REFERENCES sessions(id),
  file_path TEXT NOT NULL,
  diff TEXT NOT NULL,
  lines_added INTEGER NOT NULL,
  lines_removed INTEGER NOT NULL,
  commit_sha TEXT,
  branch TEXT,
  created_at INTEGER NOT NULL,
  correlation_confidence REAL
);

CREATE TABLE attempts (
  id INTEGER PRIMARY KEY,
  task_id INTEGER REFERENCES tasks(id),
  branch TEXT NOT NULL,
  session_id INTEGER REFERENCES sessions(id),
  created_at INTEGER NOT NULL
);

CREATE TABLE test_runs (
  id INTEGER PRIMARY KEY,
  attempt_id INTEGER REFERENCES attempts(id),
  edit_id INTEGER REFERENCES edits(id),
  command TEXT NOT NULL,
  passed INTEGER NOT NULL,
  failed INTEGER NOT NULL,
  skipped INTEGER NOT NULL,
  failed_names TEXT,
  duration_ms INTEGER NOT NULL,
  exit_code INTEGER NOT NULL,
  raw_output TEXT,
  created_at INTEGER NOT NULL,
  flaky INTEGER NOT NULL DEFAULT 0,
  counts_known INTEGER NOT NULL DEFAULT 1,
  -- Flakiness is "the same command on the same commit disagreeing with
  -- itself", which needs the commit recorded alongside the result.
  commit_sha TEXT
);

CREATE TABLE decisions (
  id INTEGER PRIMARY KEY,
  task_id INTEGER REFERENCES tasks(id),
  chosen_attempt_id INTEGER REFERENCES attempts(id),
  note TEXT,
  created_at INTEGER NOT NULL
);

CREATE INDEX idx_edits_file_path ON edits(file_path);
CREATE INDEX idx_edits_created_at ON edits(created_at);
CREATE INDEX idx_edits_commit ON edits(commit_sha);
-- Re-syncing git history must not duplicate rows. Uncommitted edits have a
-- null sha and are deliberately excluded from the constraint.
CREATE UNIQUE INDEX idx_edits_commit_file ON edits(commit_sha, file_path)
  WHERE commit_sha IS NOT NULL;
CREATE INDEX idx_prompts_session ON prompts(session_id);
CREATE INDEX idx_test_runs_attempt ON test_runs(attempt_id);
CREATE INDEX idx_test_runs_edit ON test_runs(edit_id);
CREATE INDEX idx_attempts_task ON attempts(task_id);
"#;

/// Full-text search over what people actually look for months later: the
/// prompt they wrote, and the code that changed. External-content tables keep
/// the index out of the main rows; it is rebuilt after each ingest rather than
/// maintained by triggers, which keeps correctness in one place.
const M2: &str = r#"
CREATE VIRTUAL TABLE prompts_fts USING fts5(
  text, content='prompts', content_rowid='id', tokenize='porter unicode61'
);
CREATE VIRTUAL TABLE edits_fts USING fts5(
  diff, content='edits', content_rowid='id', tokenize='porter unicode61'
);
"#;

/// Every MCP tool call is recorded with its arguments and result. The user must
/// always be able to see what the agent asked Anchor to do — this table is what
/// the live feed in the UI reads from.
const M3: &str = r#"
CREATE TABLE tool_calls (
  id INTEGER PRIMARY KEY,
  tool TEXT NOT NULL,
  arguments TEXT NOT NULL,
  result_summary TEXT,
  ok INTEGER NOT NULL DEFAULT 1,
  duration_ms INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  client TEXT
);
CREATE INDEX idx_tool_calls_created ON tool_calls(created_at);
"#;

const MIGRATIONS: &[&str] = &[M1, M2, M3];

/// Cheap for the sizes involved and immune to trigger drift.
pub fn rebuild_fts(conn: &rusqlite::Connection) -> anyhow::Result<()> {
    conn.execute_batch(
        "INSERT INTO prompts_fts(prompts_fts) VALUES('rebuild');
         INSERT INTO edits_fts(edits_fts) VALUES('rebuild');",
    )?;
    Ok(())
}

pub fn open(project_root: &Path) -> anyhow::Result<Connection> {
    let dir = project_root.join(".anchor");
    std::fs::create_dir_all(&dir)?;

    let conn = Connection::open(dir.join("anchor.db"))?;
    conn.pragma_update(None, "journal_mode", &"WAL")?;
    conn.pragma_update(None, "foreign_keys", &"ON")?;
    migrate(&conn)?;

    exclude_from_git(project_root);
    Ok(conn)
}

fn migrate(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL);")?;
    let current: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_version",
        [],
        |r| r.get(0),
    )?;

    for (i, sql) in MIGRATIONS.iter().enumerate() {
        let v = (i + 1) as i64;
        if v > current {
            conn.execute_batch(sql)?;
            conn.execute("INSERT INTO schema_version (version) VALUES (?1)", [v])?;
        }
    }
    Ok(())
}

/// `.git/info/exclude` rather than `.gitignore` — the latter belongs to the
/// user and Anchor does not modify files it does not own.
fn exclude_from_git(project_root: &Path) {
    let info = project_root.join(".git").join("info");
    if !project_root.join(".git").is_dir() {
        return;
    }
    if std::fs::create_dir_all(&info).is_err() {
        return;
    }

    let path = info.join("exclude");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    if existing.lines().any(|l| l.trim() == ".anchor/") {
        return;
    }

    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(".anchor/\n");
    let _ = std::fs::write(path, next);
}
