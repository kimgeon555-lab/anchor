use rusqlite::Connection;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub kind: &'static str,
    pub id: i64,
    pub file_path: Option<String>,
    pub snippet: String,
    pub created_at: i64,
}

/// FTS5 treats a bare user string as a query expression, so a stray quote or
/// operator would error. Quoting each token makes any input a literal search.
fn safe_query(q: &str) -> String {
    q.split_whitespace()
        .map(|t| format!("\"{}\"", t.replace('"', "")))
        .filter(|t| t.len() > 2)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn search_prompts(conn: &Connection, q: &str) -> anyhow::Result<Vec<SearchHit>> {
    let query = safe_query(q);
    if query.is_empty() {
        return Ok(Vec::new());
    }

    let mut stmt = conn.prepare(
        "SELECT p.id, snippet(prompts_fts, 0, '', '', '…', 12), p.created_at
         FROM prompts_fts
         JOIN prompts p ON p.id = prompts_fts.rowid
         WHERE prompts_fts MATCH ?1
         ORDER BY rank LIMIT 50",
    )?;
    let rows = stmt.query_map([&query], |r| {
        Ok(SearchHit {
            kind: "prompt",
            id: r.get(0)?,
            file_path: None,
            snippet: r.get(1)?,
            created_at: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn search_diffs(conn: &Connection, q: &str) -> anyhow::Result<Vec<SearchHit>> {
    let query = safe_query(q);
    if query.is_empty() {
        return Ok(Vec::new());
    }

    let mut stmt = conn.prepare(
        "SELECT e.id, e.file_path, snippet(edits_fts, 0, '', '', '…', 12), e.created_at
         FROM edits_fts
         JOIN edits e ON e.id = edits_fts.rowid
         WHERE edits_fts MATCH ?1
         ORDER BY rank LIMIT 50",
    )?;
    let rows = stmt.query_map([&query], |r| {
        Ok(SearchHit {
            kind: "diff",
            id: r.get(0)?,
            file_path: r.get(1)?,
            snippet: r.get(2)?,
            created_at: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}
