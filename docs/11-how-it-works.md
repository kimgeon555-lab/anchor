# 11 — How it works

## Shape

A Tauri v2 desktop app: a Rust backend doing file watching, git reading, test
execution and database work, and a React + TypeScript frontend rendering it. No
server, no browser tab, no daemon.

## Where everything lives

| What | Where |
|---|---|
| Project data | `<project>/.anchor/anchor.db` (SQLite) |
| Test worktrees | `<project>/.anchor/worktrees/` (transient) |
| App settings | `%APPDATA%\dev.anchor.app\config.json` |
| Agent transcripts (read only) | `~/.claude/projects/<encoded-path>/*.jsonl` |

The database is SQLite in WAL mode. You can open it with any SQLite tool while
Anchor is running.

## The data model

- **sessions** — one agent run. Agent name, its own session id, time span, branch.
- **prompts** — one instruction, belonging to a session, with the agent's own
  record id so a tool call can be traced back to it.
- **edits** — one file changed once. Diff text, line counts, commit, branch, and
  a nullable link to the prompt that caused it plus a **confidence** score.
- **tasks** / **attempts** — a task is a job; an attempt is one branch's try at it.
- **test_runs** — a command, its counts, failing test names, duration, exit code,
  raw output, whether counts are known, and whether it was flaky.
- **decisions** — which attempt you chose, and when.

`edits.prompt_id` is nullable **on purpose and permanently**. Human commits have
no prompt and never will. Any part of the UI that shows an edit handles a null
prompt as a normal case, not an error.

## How a prompt gets attached to an edit

Two mechanisms, in order of trustworthiness.

**1. Recorded tool calls (confidence 1.0).** Claude Code transcripts are JSONL,
one record per line. Assistant records contain `tool_use` entries, and an
`Edit`/`Write`/`MultiEdit` entry names the exact `file_path` it touched. Each
record has a `parentUuid`, so walking that chain upward from a tool call lands on
the user turn that caused it. That gives an exact prompt→file link — a recorded
fact, not an inference.

**2. Timestamp fallback (confidence 0.35).** Where no tool call is available, an
edit is matched to the most recent preceding prompt in the same session, within
a configurable window. This is a genuine heuristic and is frequently wrong for
commits made long after the work. Anchor stores the low confidence and the UI
says "uncertain — timestamp only" rather than presenting it as fact.

Anchor **discovers and verifies** the transcript format at runtime rather than
assuming a path. It matches directories by the working directory each transcript
records, not by a filename convention, because that convention is undocumented
and can change without warning.

## Adding another agent

Session sources sit behind a `SessionLogSource` trait: discover, then load.
Adding a second agent means writing one implementation. Nothing else changes.
Only Claude Code ships today.

## Privacy

- **No network calls.** Not for updates, not for analytics, not for anything.
- **No telemetry.** None, at all.
- **No accounts.**
- Your code, prompts and test output never leave the machine. They're in a
  SQLite file inside your own project folder.

## Performance

- Git indexing is capped at 90 days / 2000 commits and runs off the UI thread.
- Very large patches are recorded as a note rather than megabytes of text.
- The file watcher is debounced at 300ms, and repeated saves of the same
  uncommitted file replace the previous record rather than accumulating one per
  keystroke.
- The graph is windowed to 30 days by default and caps its edge count.
