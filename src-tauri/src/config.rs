use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn default_correlation_window() -> u32 {
    10
}
fn default_test_timeout() -> u32 {
    300
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub project_path: Option<String>,
    #[serde(default)]
    pub test_command: Option<String>,
    #[serde(default = "default_correlation_window")]
    pub correlation_window_mins: u32,
    #[serde(default = "default_test_timeout")]
    pub test_timeout_secs: u32,
    #[serde(default)]
    pub session_log_dir_override: Option<String>,
    /// Phase 8 writes to the user's CLAUDE.md. It stays off until asked for.
    #[serde(default)]
    pub context_writeback_enabled: bool,
    /// Extra commands the *user* has approved for `anchor_run_tests`. Only ever
    /// edited from settings — no agent-facing path writes to this.
    #[serde(default)]
    pub approved_commands: Vec<String>,
    /// The kill switch. When true the MCP server refuses every call.
    #[serde(default)]
    pub agent_tools_disabled: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            project_path: None,
            test_command: None,
            correlation_window_mins: default_correlation_window(),
            test_timeout_secs: default_test_timeout(),
            session_log_dir_override: None,
            context_writeback_enabled: false,
            approved_commands: Vec::new(),
            agent_tools_disabled: false,
        }
    }
}

impl AppConfig {
    pub fn load(dir: &Path) -> Self {
        let file = dir.join("config.json");
        std::fs::read_to_string(file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(dir.join("config.json"), json)?;
        Ok(())
    }
}

pub fn config_path_for(dir: &Path) -> PathBuf {
    dir.join("config.json")
}
