use git2::{Delta, DiffOptions, Patch, Repository, Sort};
use rusqlite::{params, Connection};
use std::path::Path;

const MAX_COMMITS: usize = 2000;
const HISTORY_DAYS: i64 = 90;
/// A single patch larger than this is almost always a vendored blob or a
/// lockfile. Record that it happened, not megabytes of text.
const MAX_PATCH_BYTES: usize = 256 * 1024;

pub fn current_branch(root: &Path) -> Option<String> {
    let repo = Repository::open(root).ok()?;
    let head = repo.head().ok()?;
    head.shorthand().map(|s| s.to_string())
}

fn norm(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Walks history newest-first and records one edit row per file per commit.
/// These rows have `prompt_id = NULL` — we have no idea what caused them yet,
/// and many never will have a cause, being human-authored.
pub fn sync_history(conn: &mut Connection, root: &Path) -> anyhow::Result<usize> {
    let repo = Repository::open(root)?;
    if repo.head().is_err() {
        // Unborn branch: a repo with no commits is valid and not an error.
        return Ok(0);
    }

    let cutoff_secs = (crate::state::now_ms() / 1000) - HISTORY_DAYS * 86_400;

    // Every local branch, not just HEAD. Comparing attempts is the whole point
    // of the product, and an attempt lives on a branch that is not checked out.
    let mut branches: Vec<(String, git2::Oid)> = Vec::new();
    for b in repo.branches(Some(git2::BranchType::Local))? {
        let (b, _) = b?;
        if let (Ok(Some(name)), Some(oid)) = (b.name(), b.get().target()) {
            branches.push((name.to_string(), oid));
        }
    }

    // The base is what side branches are measured against, so their own
    // commits get attributed to them rather than to main.
    let base = repo
        .head()
        .ok()
        .and_then(|h| h.shorthand().map(String::from))
        .or_else(|| {
            branches
                .iter()
                .find(|(n, _)| n == "main" || n == "master")
                .map(|(n, _)| n.clone())
        });
    let base_oid = base
        .as_ref()
        .and_then(|bn| branches.iter().find(|(n, _)| n == bn).map(|(_, o)| *o));

    let mut inserted = 0usize;
    let tx = conn.transaction()?;

    for (branch_name, tip) in &branches {
        let mut revwalk = repo.revwalk()?;
        revwalk.set_sorting(Sort::TIME)?;
        revwalk.push(*tip)?;
        if Some(branch_name) != base.as_ref() {
            if let Some(b) = base_oid {
                // Only the commits unique to this branch belong to it.
                revwalk.hide(b)?;
            }
        }
        let branch = Some(branch_name.clone());

    for oid in revwalk.take(MAX_COMMITS) {
        let oid = oid?;
        let commit = repo.find_commit(oid)?;
        let secs = commit.time().seconds();
        if secs < cutoff_secs {
            break;
        }

        let tree = commit.tree()?;
        let parent_tree = commit.parent(0).ok().and_then(|p| p.tree().ok());

        let mut opts = DiffOptions::new();
        opts.context_lines(3).ignore_whitespace(false);
        let diff =
            repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(&mut opts))?;

        let sha = oid.to_string();
        let created_at = secs * 1000;

        for idx in 0..diff.deltas().len() {
            let delta = match diff.get_delta(idx) {
                Some(d) => d,
                None => continue,
            };
            if matches!(delta.status(), Delta::Unmodified | Delta::Ignored) {
                continue;
            }

            let path = delta
                .new_file()
                .path()
                .or_else(|| delta.old_file().path())
                .map(norm);
            let Some(path) = path else { continue };

            let (text, added, removed) = match Patch::from_diff(&diff, idx) {
                Ok(Some(mut patch)) => {
                    let (_, a, r) = patch.line_stats().unwrap_or((0, 0, 0));
                    let buf = patch.to_buf().ok();
                    let text = buf
                        .as_ref()
                        .and_then(|b| b.as_str())
                        .unwrap_or("")
                        .to_string();
                    if text.len() > MAX_PATCH_BYTES {
                        (
                            format!(
                                "[patch omitted: {} bytes across {} added / {} removed lines]",
                                text.len(),
                                a,
                                r
                            ),
                            a as i64,
                            r as i64,
                        )
                    } else {
                        (text, a as i64, r as i64)
                    }
                }
                // Binary files produce no textual patch. Record the event.
                _ => ("[binary file]".to_string(), 0, 0),
            };

            let n = tx.execute(
                "INSERT OR IGNORE INTO edits
                   (prompt_id, session_id, file_path, diff, lines_added, lines_removed,
                    commit_sha, branch, created_at, correlation_confidence)
                 VALUES (NULL, NULL, ?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL)",
                params![path, text, added, removed, sha, branch, created_at],
            )?;
            inserted += n;
        }
    }
    }

    tx.commit()?;
    Ok(inserted)
}

/// Diff of one working-tree file against HEAD, used by the watcher to record
/// an uncommitted edit. Returns None when the file is unchanged or ignored.
pub fn uncommitted_diff(root: &Path, rel: &str) -> Option<(String, i64, i64)> {
    let repo = Repository::open(root).ok()?;
    let head_tree = repo.head().ok()?.peel_to_tree().ok();

    let mut opts = DiffOptions::new();
    opts.context_lines(3)
        .pathspec(rel)
        .include_untracked(true)
        .recurse_untracked_dirs(false);

    let diff = repo
        .diff_tree_to_workdir_with_index(head_tree.as_ref(), Some(&mut opts))
        .ok()?;

    for idx in 0..diff.deltas().len() {
        let delta = diff.get_delta(idx)?;
        let path = delta.new_file().path().or_else(|| delta.old_file().path())?;
        if norm(path) != rel {
            continue;
        }
        let mut patch = Patch::from_diff(&diff, idx).ok().flatten()?;
        let (_, a, r) = patch.line_stats().unwrap_or((0, 0, 0));
        if a == 0 && r == 0 {
            return None;
        }
        let buf = patch.to_buf().ok()?;
        let text = buf.as_str()?.to_string();
        let text = if text.len() > MAX_PATCH_BYTES {
            format!("[patch omitted: {} bytes]", text.len())
        } else {
            text
        };
        return Some((text, a as i64, r as i64));
    }
    None
}

/// Uses the repository's own ignore rules rather than a hardcoded list, so a
/// project's `.gitignore` is respected without reimplementing it.
pub fn is_ignored(root: &Path, rel: &str) -> bool {
    match Repository::open(root) {
        Ok(repo) => repo.status_should_ignore(Path::new(rel)).unwrap_or(false),
        Err(_) => false,
    }
}
