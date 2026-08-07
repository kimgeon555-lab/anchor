use serde_json::Value;
use std::path::Path;

/// Best guess only. The command is shown in settings and is never run until
/// the user has seen it.
pub fn detect(root: &Path) -> Option<String> {
    // JavaScript: trust the declared script rather than assuming a runner.
    let pkg = root.join("package.json");
    if pkg.is_file() {
        if let Ok(text) = std::fs::read_to_string(&pkg) {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                let scripts = v.get("scripts").and_then(|s| s.as_object());
                if let Some(scripts) = scripts {
                    for candidate in ["test", "test:unit", "vitest", "jest"] {
                        if scripts.contains_key(candidate) {
                            return Some(format!("npm run {candidate}"));
                        }
                    }
                }
            }
        }
    }

    if root.join("pytest.ini").is_file() || root.join("tox.ini").is_file() {
        return Some("pytest -q".into());
    }

    let pyproject = root.join("pyproject.toml");
    if pyproject.is_file() {
        if let Ok(text) = std::fs::read_to_string(&pyproject) {
            if text.contains("[tool.pytest") || text.contains("pytest") {
                return Some("pytest -q".into());
            }
        }
    }
    if root.join("setup.py").is_file() || root.join("requirements.txt").is_file() {
        return Some("pytest -q".into());
    }

    if root.join("Cargo.toml").is_file() {
        return Some("cargo test".into());
    }

    if root.join("go.mod").is_file() {
        return Some("go test ./...".into());
    }

    // Only claim `make test` if such a target actually exists.
    let makefile = root.join("Makefile");
    if makefile.is_file() {
        if let Ok(text) = std::fs::read_to_string(&makefile) {
            if text.lines().any(|l| l.starts_with("test:")) {
                return Some("make test".into());
            }
        }
    }

    None
}
