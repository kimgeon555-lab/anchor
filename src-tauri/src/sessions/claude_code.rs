use super::{
    home_dir, parse_iso8601_ms, same_dir, DiscoveryReport, RawPrompt, SessionLog,
    SessionLogSource, ToolEdit,
};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Tools whose invocation means a file on disk changed.
const EDIT_TOOLS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];

/// Records that are machinery rather than something the user typed.
fn is_meta_text(t: &str) -> bool {
    let t = t.trim_start();
    t.starts_with("<local-command-")
        || t.starts_with("<command-")
        || t.starts_with("<system-reminder>")
        || t.starts_with("Caveat:")
}

pub struct ClaudeCode;

fn read_json_lines(path: &Path, limit: Option<usize>) -> Vec<Value> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);
    let mut out = Vec::new();
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            out.push(v);
        }
        if let Some(n) = limit {
            if out.len() >= n {
                break;
            }
        }
    }
    out
}

/// The `cwd` a transcript records is authoritative. Directory-name encoding is
/// only a fallback, because that convention is undocumented and can change.
fn dir_matches_project(dir: &Path, project_root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.extension().map(|x| x != "jsonl").unwrap_or(true) {
            continue;
        }
        for rec in read_json_lines(&p, Some(60)) {
            if let Some(cwd) = rec.get("cwd").and_then(|v| v.as_str()) {
                if !cwd.is_empty() && same_dir(Path::new(cwd), project_root) {
                    return true;
                }
            }
        }
    }
    false
}

fn encoded_name(project_root: &Path) -> String {
    project_root
        .to_string_lossy()
        .chars()
        .map(|c| if c == ':' || c == '\\' || c == '/' { '-' } else { c })
        .collect()
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => {
            let mut parts = Vec::new();
            for b in blocks {
                // tool_result blocks also arrive as `user` records; they are
                // not prompts and must not be treated as such.
                if b.get("type").and_then(|t| t.as_str()) == Some("text") {
                    if let Some(t) = b.get("text").and_then(|t| t.as_str()) {
                        parts.push(t.to_string());
                    }
                }
            }
            parts.join("\n")
        }
        _ => String::new(),
    }
}

impl SessionLogSource for ClaudeCode {
    fn name(&self) -> &'static str {
        "claude-code"
    }

    fn discover(&self, project_root: &Path, override_dir: Option<&Path>) -> DiscoveryReport {
        let mut report = DiscoveryReport::default();

        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(o) = override_dir {
            candidates.push(o.to_path_buf());
        }
        if let Some(home) = home_dir() {
            candidates.push(home.join(".claude").join("projects").join(encoded_name(project_root)));
        }
        candidates.push(project_root.join(".claude").join("projects"));

        for c in &candidates {
            report.searched_paths.push(c.display().to_string());
        }

        let mut found: Option<PathBuf> = candidates.iter().find(|c| c.is_dir()).cloned();

        // Nothing at the expected name — scan every project dir and match on
        // the `cwd` each transcript records.
        if found.is_none() {
            if let Some(home) = home_dir() {
                let base = home.join(".claude").join("projects");
                report.searched_paths.push(format!("{} (scan by cwd)", base.display()));
                if let Ok(entries) = std::fs::read_dir(&base) {
                    for e in entries.flatten() {
                        if e.path().is_dir() && dir_matches_project(&e.path(), project_root) {
                            found = Some(e.path());
                            report.notes.push(
                                "matched by the cwd recorded inside the transcript, not by directory name"
                                    .into(),
                            );
                            break;
                        }
                    }
                }
            }
        }

        let Some(root) = found else {
            report
                .notes
                .push("no Claude Code session directory found for this project".into());
            return report;
        };

        let files: Vec<PathBuf> = std::fs::read_dir(&root)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().map(|x| x == "jsonl").unwrap_or(false))
                    .collect()
            })
            .unwrap_or_default();

        report.found_root = Some(root.display().to_string());
        report.file_count = files.len();

        if files.is_empty() {
            report.notes.push("directory exists but contains no .jsonl transcripts".into());
            return report;
        }

        report.format = Some("JSON Lines — one record per line".into());

        if let Some(first) = files.first() {
            let recs = read_json_lines(first, Some(40));
            let mut keys: Vec<String> = Vec::new();
            for r in &recs {
                if let Some(o) = r.as_object() {
                    for k in o.keys() {
                        if !keys.contains(k) {
                            keys.push(k.clone());
                        }
                    }
                }
            }
            keys.sort();
            report.sample_record_keys = keys;

            // Shape only. Never conversation content.
            if let Some(r) = recs.iter().find(|r| r.get("type").is_some()) {
                let shape: Vec<String> = r
                    .as_object()
                    .map(|o| {
                        o.iter()
                            .map(|(k, v)| {
                                let ty = match v {
                                    Value::Null => "null",
                                    Value::Bool(_) => "bool",
                                    Value::Number(_) => "number",
                                    Value::String(_) => "string",
                                    Value::Array(_) => "array",
                                    Value::Object(_) => "object",
                                };
                                format!("{k}: {ty}")
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                report.sample_record = Some(shape.join(", "));
            }

            let has_tools = recs.iter().any(|r| {
                r.get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(|c| c.as_array())
                    .map(|bs| bs.iter().any(|b| b.get("type").and_then(|t| t.as_str()) == Some("tool_use")))
                    .unwrap_or(false)
            });
            if has_tools {
                report.notes.push(
                    "transcripts record tool calls, so edits can be attributed to prompts exactly rather than by timestamp"
                        .into(),
                );
            }
        }

        report
    }

    fn load(&self, dir: &Path) -> anyhow::Result<Vec<SessionLog>> {
        let mut out = Vec::new();

        let entries = std::fs::read_dir(dir)?;
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().map(|x| x != "jsonl").unwrap_or(true) {
                continue;
            }

            let recs = read_json_lines(&path, None);
            if recs.is_empty() {
                continue;
            }

            // uuid -> parent uuid, so a tool call can be traced to its prompt.
            let mut parent: HashMap<String, String> = HashMap::new();
            let mut prompt_uuids: HashMap<String, ()> = HashMap::new();

            let mut prompts: Vec<RawPrompt> = Vec::new();
            let mut tool_edits: Vec<ToolEdit> = Vec::new();
            let mut external_id = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let mut branch: Option<String> = None;
            let mut cwd: Option<String> = None;
            let (mut started, mut ended) = (i64::MAX, i64::MIN);
            let mut seq = 0i64;

            for r in &recs {
                let ty = r.get("type").and_then(|v| v.as_str()).unwrap_or("");
                let uuid = r.get("uuid").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let ts = r
                    .get("timestamp")
                    .and_then(|v| v.as_str())
                    .and_then(parse_iso8601_ms);

                if let Some(p) = r.get("parentUuid").and_then(|v| v.as_str()) {
                    if !uuid.is_empty() {
                        parent.insert(uuid.clone(), p.to_string());
                    }
                }
                if let Some(s) = r.get("sessionId").and_then(|v| v.as_str()) {
                    if !s.is_empty() {
                        external_id = s.to_string();
                    }
                }
                if branch.is_none() {
                    branch = r
                        .get("gitBranch")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(String::from);
                }
                if cwd.is_none() {
                    cwd = r
                        .get("cwd")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(String::from);
                }
                if let Some(t) = ts {
                    started = started.min(t);
                    ended = ended.max(t);
                }

                let is_side = r.get("isSidechain").and_then(|v| v.as_bool()).unwrap_or(false);
                let is_meta = r.get("isMeta").and_then(|v| v.as_bool()).unwrap_or(false);

                match ty {
                    "user" if !is_side && !is_meta => {
                        let user_type = r.get("userType").and_then(|v| v.as_str()).unwrap_or("external");
                        if user_type != "external" {
                            continue;
                        }
                        let text = r
                            .get("message")
                            .and_then(|m| m.get("content"))
                            .map(text_of)
                            .unwrap_or_default();
                        let text = text.trim().to_string();
                        if text.is_empty() || is_meta_text(&text) {
                            continue;
                        }
                        seq += 1;
                        prompt_uuids.insert(uuid.clone(), ());
                        prompts.push(RawPrompt {
                            uuid: uuid.clone(),
                            text,
                            ts: ts.unwrap_or(0),
                            sequence: seq,
                        });
                    }
                    "assistant" if !is_side => {
                        let Some(blocks) = r
                            .get("message")
                            .and_then(|m| m.get("content"))
                            .and_then(|c| c.as_array())
                        else {
                            continue;
                        };
                        for b in blocks {
                            if b.get("type").and_then(|t| t.as_str()) != Some("tool_use") {
                                continue;
                            }
                            let name = b.get("name").and_then(|n| n.as_str()).unwrap_or("");
                            if !EDIT_TOOLS.contains(&name) {
                                continue;
                            }
                            let Some(fp) = b
                                .get("input")
                                .and_then(|i| i.get("file_path"))
                                .and_then(|f| f.as_str())
                            else {
                                continue;
                            };
                            tool_edits.push(ToolEdit {
                                file_path: fp.replace('\\', "/"),
                                ts: ts.unwrap_or(0),
                                prompt_uuid: Some(uuid.clone()),
                            });
                        }
                    }
                    _ => {}
                }
            }

            // Resolve each tool call to the prompt that caused it by walking
            // the parent chain. Depth-capped so a malformed chain cannot spin.
            for te in tool_edits.iter_mut() {
                let mut cur = te.prompt_uuid.clone();
                let mut resolved = None;
                for _ in 0..512 {
                    let Some(u) = cur else { break };
                    if prompt_uuids.contains_key(&u) {
                        resolved = Some(u);
                        break;
                    }
                    cur = parent.get(&u).cloned();
                }
                te.prompt_uuid = resolved;
            }

            if prompts.is_empty() && tool_edits.is_empty() {
                continue;
            }

            out.push(SessionLog {
                external_id,
                agent: "claude-code",
                started_at: if started == i64::MAX { 0 } else { started },
                ended_at: if ended == i64::MIN { None } else { Some(ended) },
                branch,
                cwd,
                prompts,
                tool_edits,
            });
        }

        Ok(out)
    }
}
