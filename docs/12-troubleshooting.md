# 12 — Troubleshooting

### "no agent session data found — showing git history only"

Anchor couldn't find Claude Code transcripts for this project. Everything still
works; edits just have no prompt attached.

- You haven't used Claude Code in this folder → expected, nothing to fix.
- You have, but they're stored somewhere unusual → Settings → **Agent session
  logs**, enter the directory, then **Re-index this project**.
- Anchor matches transcripts by the working directory they record. If you've
  **moved or renamed the project folder** since those sessions, the recorded
  path no longer matches this one.

### The sidebar is empty

- Not a git repository, and nothing has been edited since you opened it. Anchor
  needs either git history or a live edit to have anything to show.
- The repo has no commits yet. A branch with no commits is valid and Anchor
  handles it, but there's nothing to index.
- History older than 90 days is not indexed by design.

### Compare says "no multi-attempt tasks yet"

Anchor groups branches into a task when their originating prompts are
near-identical and they were created close together. If your branches are
genuinely attempts at one task but weren't grouped, group them manually.

Also check the branches actually contain commits of their own. A branch pointing
at the same commit as `main` has no unique work to show.

### A test run fails immediately with missing modules

Almost always the dependency issue, not your code. Test worktrees don't have
`node_modules` or a virtualenv — see [page 07](07-running-tests.md). Press
**Output** on the column and read the actual error; an environmental failure
looks nothing like a test failure once you see it.

### The verdict says "counts unknown"

No output parser matched. Anchor knows only the exit code — zero passed,
non-zero failed. It reports that honestly instead of inventing counts. Check
**Output** to see what your runner actually printed.

### A result is marked flaky

The same command on the same commit gave a different answer than last time.
That's a real signal about your test suite, not an Anchor bug. Run it again to
see which way it lands.

### `⌘K` finds nothing

The search index rebuilds after each git sync and session ingest. If it looks
stale, Settings → **Re-index this project**. Search also needs at least two
characters.

### "working tree has uncommitted changes"

**Use this** refuses to merge into a dirty tree, on purpose — a merge you can't
cleanly back out of is worse than no merge. Commit or stash, then retry.

### A merge said it conflicted and nothing happened

That's the designed behaviour. On conflict Anchor runs `git merge --abort` and
leaves your tree exactly as it was. Merge it manually if you want to resolve the
conflicts yourself.

### The window won't come to the front

Windows stops background processes stealing focus. Click **Anchor** in the
taskbar.

### Build fails with `LNK1181`

The Windows SDK or MSVC build tools aren't fully installed — and if you started
the build while the installer was still running, this is exactly what you get.
Wait for it to finish and rebuild.

### Starting completely fresh

Delete `<project>/.anchor/` to wipe project data, and
`%APPDATA%\dev.anchor.app\config.json` to reset settings. Neither touches your
source code. Anchor re-indexes from git on next open.
