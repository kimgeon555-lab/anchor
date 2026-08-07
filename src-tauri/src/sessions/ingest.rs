use super::{SessionLog, SessionLogSource};
use crate::project::dunce_canonicalize;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;

/// A tool call names the file it edited, so when both agree on the file the
/// attribution is a fact, not a guess.
const EXACT_MS: i64 = 5 * 60 * 1000;

const CONF_EXACT: f64 = 1.0;
const CONF_FILE_MATCH: f64 = 0.75;
const CONF_TIME_ONLY: f64 = 0.35;

fn to_relative(root: &Path, abs: &str) -> Option<String> {
    let p = dunce_canonicalize(Path::new(abs));
    let root = dunce_canonicalize(root);
    let rel = p.strip_prefix(&root).ok()?;
    let s = rel.to_string_lossy().replace('\\', "/");
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub struct IngestOutcome {
    pub sessions: usize,
    pub prompts: usize,
    pub correlated: usize,
}

pub fn ingest(
    conn: &mut Connection,
    root: &Path,
    logs: Vec<SessionLog>,
    window_mins: u32,
) -> anyhow::Result<IngestOutcome> {
    let window_ms = window_mins as i64 * 60_000;
    let tx = conn.transaction()?;

    let mut n_sessions = 0usize;
    let mut n_prompts = 0usize;
    // (relative file path, timestamp) -> prompt row id
    let mut tool_map: Vec<(String, i64, i64)> = Vec::new();

    for log in &logs {
        tx.execute(
            "INSERT OR IGNORE INTO sessions (agent, external_id, started_at, ended_at, branch)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                log.agent,
                log.external_id,
                log.started_at,
                log.ended_at,
                log.branch
            ],
        )?;
        let session_id: i64 = tx.query_row(
            "SELECT id FROM sessions WHERE external_id = ?1",
            [&log.external_id],
            |r| r.get(0),
        )?;
        n_sessions += 1;

        let mut uuid_to_prompt: HashMap<String, i64> = HashMap::new();
        for p in &log.prompts {
            tx.execute(
                "INSERT OR IGNORE INTO prompts
                   (session_id, text, created_at, sequence, external_uuid)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![session_id, p.text, p.ts, p.sequence, p.uuid],
            )?;
            let id: Option<i64> = tx
                .query_row(
                    "SELECT id FROM prompts WHERE external_uuid = ?1",
                    [&p.uuid],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(id) = id {
                uuid_to_prompt.insert(p.uuid.clone(), id);
                n_prompts += 1;
            }
        }

        for te in &log.tool_edits {
            let (Some(rel), Some(uuid)) = (to_relative(root, &te.file_path), te.prompt_uuid.as_ref())
            else {
                continue;
            };
            if let Some(pid) = uuid_to_prompt.get(uuid) {
                tool_map.push((rel, te.ts, *pid));
            }
        }

        // Attach the session to edits recorded on the same branch during its
        // lifetime, so per-file history knows which agent run produced it.
        if let Some(end) = log.ended_at {
            tx.execute(
                "UPDATE edits SET session_id = ?1
                 WHERE session_id IS NULL AND created_at BETWEEN ?2 AND ?3",
                params![session_id, log.started_at - window_ms, end + window_ms],
            )?;
        }
    }

    // ---- correlation -----------------------------------------------------
    let mut correlated = 0usize;

    // Pass 1: the file names match a recorded tool call. High confidence.
    for (rel, ts, prompt_id) in &tool_map {
        let mut stmt = tx.prepare(
            "SELECT id, created_at FROM edits
             WHERE prompt_id IS NULL AND file_path = ?1
               AND ABS(created_at - ?2) <= ?3
             ORDER BY ABS(created_at - ?2) ASC LIMIT 1",
        )?;
        let hit: Option<(i64, i64)> = stmt
            .query_row(params![rel, ts, window_ms], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;

        if let Some((edit_id, edit_ts)) = hit {
            let confidence = if (edit_ts - ts).abs() <= EXACT_MS {
                CONF_EXACT
            } else {
                CONF_FILE_MATCH
            };
            drop(stmt);
            tx.execute(
                "UPDATE edits SET prompt_id = ?1, correlation_confidence = ?2 WHERE id = ?3",
                params![prompt_id, confidence, edit_id],
            )?;
            correlated += 1;
        }
    }

    // Pass 2: timestamp only. This is a heuristic and is scored as one — an
    // edit belongs to the most recent preceding prompt in the same session.
    {
        let mut stmt = tx.prepare(
            "UPDATE edits SET
               prompt_id = (
                 SELECT p.id FROM prompts p
                 WHERE p.session_id = edits.session_id
                   AND p.created_at <= edits.created_at
                   AND edits.created_at - p.created_at <= ?1
                 ORDER BY p.created_at DESC LIMIT 1
               ),
               correlation_confidence = ?2
             WHERE prompt_id IS NULL AND session_id IS NOT NULL
               AND EXISTS (
                 SELECT 1 FROM prompts p
                 WHERE p.session_id = edits.session_id
                   AND p.created_at <= edits.created_at
                   AND edits.created_at - p.created_at <= ?1
               )",
        )?;
        correlated += stmt.execute(params![window_ms, CONF_TIME_ONLY])?;
    }

    tx.commit()?;

    Ok(IngestOutcome {
        sessions: n_sessions,
        prompts: n_prompts,
        correlated,
    })
}

/// v1 ships one source. The trait exists so a second agent is an addition
/// rather than a rewrite.
pub fn sources() -> Vec<Box<dyn SessionLogSource>> {
    vec![Box::new(super::claude_code::ClaudeCode)]
}
