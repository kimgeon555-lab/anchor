use serde::Serialize;

/// Mirrors `Status` in the frontend. The only four states color may express.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Fail,
    Neutral,
    Flaky,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub edit_count: i64,
    pub last_edit_ms: i64,
    pub status: Status,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Edit {
    pub id: i64,
    pub prompt_id: Option<i64>,
    pub session_id: Option<i64>,
    pub file_path: String,
    pub diff: String,
    pub lines_added: i64,
    pub lines_removed: i64,
    pub commit_sha: Option<String>,
    pub branch: Option<String>,
    pub created_at: i64,
    pub correlation_confidence: Option<f64>,
    /// From the most recent test run tied to this edit; Neutral when none.
    pub status: Status,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub id: i64,
    pub session_id: i64,
    pub text: String,
    pub created_at: i64,
    pub sequence: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: i64,
    pub agent: String,
    pub external_id: Option<String>,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub branch: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestRun {
    pub id: i64,
    pub attempt_id: Option<i64>,
    pub edit_id: Option<i64>,
    pub command: String,
    pub passed: i64,
    pub failed: i64,
    pub skipped: i64,
    pub failed_names: Vec<String>,
    pub duration_ms: i64,
    pub exit_code: i64,
    pub raw_output: Option<String>,
    pub created_at: i64,
    pub flaky: bool,
    pub counts_known: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: i64,
    pub label: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub id: i64,
    pub task_id: Option<i64>,
    pub branch: String,
    pub session_id: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptDetail {
    pub attempt: Attempt,
    pub test_run: Option<TestRun>,
    pub files_touched: i64,
    pub lines_added: i64,
    pub lines_removed: i64,
    pub diff: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditDetail {
    pub edit: Edit,
    pub prompt: Option<Prompt>,
    pub session: Option<Session>,
    pub test_run: Option<TestRun>,
}
