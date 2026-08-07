pub mod claude_code;
pub mod ingest;

use serde::Serialize;
use std::path::{Path, PathBuf};

/// One user turn. `uuid` lets tool calls be traced back to their cause.
#[derive(Debug, Clone)]
pub struct RawPrompt {
    pub uuid: String,
    pub text: String,
    pub ts: i64,
    pub sequence: i64,
}

/// A file the agent actually edited, taken from a recorded tool call rather
/// than inferred. `prompt_uuid` is resolved by walking the parent chain.
#[derive(Debug, Clone)]
pub struct ToolEdit {
    pub file_path: String,
    pub ts: i64,
    pub prompt_uuid: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SessionLog {
    pub external_id: String,
    pub agent: &'static str,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub branch: Option<String>,
    pub cwd: Option<String>,
    pub prompts: Vec<RawPrompt>,
    pub tool_edits: Vec<ToolEdit>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryReport {
    pub searched_paths: Vec<String>,
    pub found_root: Option<String>,
    pub file_count: usize,
    pub format: Option<String>,
    pub sample_record_keys: Vec<String>,
    /// Structure only — never conversation content.
    pub sample_record: Option<String>,
    pub notes: Vec<String>,
}

/// Adding a second agent means adding an implementation here and nothing else.
pub trait SessionLogSource: Send + Sync {
    fn name(&self) -> &'static str;

    /// Must verify what it finds at runtime rather than trusting a path
    /// convention, and explain itself when it finds nothing.
    fn discover(&self, project_root: &Path, override_dir: Option<&Path>) -> DiscoveryReport;

    fn load(&self, dir: &Path) -> anyhow::Result<Vec<SessionLog>>;
}

/// Parses the `2026-07-31T12:35:23.369Z` form the transcripts use. Returns
/// None on anything else rather than guessing a wrong instant.
pub fn parse_iso8601_ms(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' {
        return None;
    }
    let num = |a: usize, z: usize| -> Option<i64> { s.get(a..z)?.parse::<i64>().ok() };

    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, sec) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let ms = if b.len() > 20 && b[19] == b'.' {
        s.get(20..23).and_then(|f| f.parse::<i64>().ok()).unwrap_or(0)
    } else {
        0
    };

    // days_from_civil (Howard Hinnant's algorithm)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;

    Some(((days * 86_400 + h * 3600 + mi * 60 + sec) * 1000) + ms)
}

/// Compares two directories as the same location without tripping over
/// separators, case, or Windows verbatim prefixes.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| -> String {
        crate::project::dunce_canonicalize(p)
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    norm(a) == norm(b)
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}
