use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub path: String,
    pub name: String,
    pub is_git_repo: bool,
    pub current_branch: Option<String>,
}

/// Reads `.git/HEAD` directly rather than opening the repo. Phase 0 has no
/// business touching git properly, and this is enough to label the settings
/// pane honestly.
fn head_branch(root: &Path) -> Option<String> {
    let head = std::fs::read_to_string(root.join(".git").join("HEAD")).ok()?;
    let head = head.trim();
    head.strip_prefix("ref: refs/heads/").map(|s| s.to_string())
}

impl ProjectInfo {
    pub fn probe(path: &Path) -> anyhow::Result<Self> {
        if !path.is_dir() {
            anyhow::bail!("not a directory: {}", path.display());
        }
        let canonical = dunce_canonicalize(path);
        let name = canonical
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| canonical.to_string_lossy().to_string());
        let is_git_repo = canonical.join(".git").exists();

        Ok(Self {
            path: canonical.to_string_lossy().to_string(),
            name,
            is_git_repo,
            current_branch: if is_git_repo {
                head_branch(&canonical)
            } else {
                None
            },
        })
    }
}

/// `std::fs::canonicalize` on Windows returns `\\?\C:\...` paths, which leak
/// into the UI and break some child processes. Strip the prefix when it is safe.
pub fn dunce_canonicalize(p: &Path) -> PathBuf {
    match std::fs::canonicalize(p) {
        Ok(c) => {
            let s = c.to_string_lossy().to_string();
            if let Some(stripped) = s.strip_prefix(r"\\?\") {
                if stripped.len() > 2 && stripped.as_bytes()[1] == b':' {
                    return PathBuf::from(stripped);
                }
            }
            c
        }
        Err(_) => p.to_path_buf(),
    }
}
