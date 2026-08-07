use crate::config::AppConfig;
use crate::db;
use crate::project::ProjectInfo;
use rusqlite::Connection;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub last_sync_ms: Option<i64>,
    pub edit_count: i64,
    pub indexing: bool,
    /// Set when agent session logs could not be found. Drives the banner.
    pub degraded_reason: Option<String>,
}

pub struct AppState {
    pub config_dir: PathBuf,
    pub config: Mutex<AppConfig>,
    pub project: Mutex<Option<ProjectInfo>>,
    pub sync: Mutex<SyncStatus>,
    pub db: Mutex<Option<Connection>>,
    /// Held only to keep the watch alive; dropping it stops the watcher.
    pub watcher: Mutex<Option<notify::RecommendedWatcher>>,
    /// The test-run queue lives here rather than in Tauri's registry so the
    /// MCP server and the `serve` CLI can drive it without an AppHandle.
    pub runner: crate::testing::Runner,
    pub mcp: Mutex<McpStatus>,
    /// Polls lane branches; dropping it stops the poll.
    pub lanes: Mutex<Option<crate::lanes::LaneWatcher>>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub running: bool,
    /// Set once a client completes the MCP handshake.
    pub client: Option<String>,
    pub started_at: Option<i64>,
    /// Flipped by the kill switch; the server checks it before every call.
    pub disabled: bool,
}

impl AppState {
    pub fn new(config_dir: PathBuf) -> Self {
        let config = AppConfig::load(&config_dir);
        let project = config
            .project_path
            .as_ref()
            .map(PathBuf::from)
            .and_then(|p| ProjectInfo::probe(&p).ok());

        let conn = project
            .as_ref()
            .and_then(|p| match db::open(&PathBuf::from(&p.path)) {
                Ok(c) => Some(c),
                Err(e) => {
                    eprintln!("anchor: could not open database: {e}");
                    None
                }
            });

        let state = Self {
            config_dir,
            config: Mutex::new(config),
            project: Mutex::new(project),
            sync: Mutex::new(SyncStatus::default()),
            db: Mutex::new(conn),
            watcher: Mutex::new(None),
            runner: Default::default(),
            mcp: Mutex::new(McpStatus::default()),
            lanes: Mutex::new(None),
        };
        state.refresh_edit_count();
        state
    }

    pub fn open_db_for(&self, root: &PathBuf) -> anyhow::Result<()> {
        let conn = db::open(root)?;
        let mut slot = self
            .db
            .lock()
            .map_err(|_| anyhow::anyhow!("db lock poisoned"))?;
        *slot = Some(conn);
        Ok(())
    }

    /// Runs `f` against the open database, or fails clearly if no project is
    /// open. Every query command goes through here.
    pub fn with_db<T>(
        &self,
        f: impl FnOnce(&Connection) -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        let guard = self
            .db
            .lock()
            .map_err(|_| anyhow::anyhow!("db lock poisoned"))?;
        let conn = guard
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("no project open"))?;
        f(conn)
    }

    pub fn with_db_mut<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        let mut guard = self
            .db
            .lock()
            .map_err(|_| anyhow::anyhow!("db lock poisoned"))?;
        let conn = guard
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("no project open"))?;
        f(conn)
    }

    pub fn refresh_edit_count(&self) {
        let count = self.with_db(db::queries::count_edits).unwrap_or(0);
        if let Ok(mut s) = self.sync.lock() {
            s.edit_count = count;
        }
    }

    pub fn project_root(&self) -> Option<PathBuf> {
        self.project
            .lock()
            .ok()
            .and_then(|p| p.as_ref().map(|i| PathBuf::from(&i.path)))
    }

    pub fn persist(&self) -> anyhow::Result<()> {
        let cfg = self
            .config
            .lock()
            .map_err(|_| anyhow::anyhow!("config lock poisoned"))?;
        cfg.save(&self.config_dir)
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
