# Anchor

Anchor watches AI coding agents work on your codebase, records what they did and
why, and tells you **which attempt actually worked** — measured by your test
suite, not by reading diffs.

Everything is local. No accounts, no cloud, no telemetry.

## Install

Needs Node 18+, Rust (stable), a C toolchain, and `git` on your PATH.

```bash
npm install && npm run app
```

The first build compiles a few hundred crates and takes a few minutes. For a
standalone binary: `npm run app:build`.

## Connect it to Claude Code

Anchor's tools reach Claude Code over MCP. Claude Code **starts the server
itself**, so Anchor does not need to be open for the tools to work.

```bash
claude mcp add anchor -- anchor serve --project /path/to/your/project
```

Settings → *Claude Code connection* shows this line filled in for your project,
with a copy button. Once connected, Claude can call:

| Tool | What it does |
|---|---|
| `anchor_run_tests` | Runs your suite against a branch in an isolated worktree |
| `anchor_get_past_failures` | What was already tried on a file, and what broke |
| `anchor_log_attempt` | Registers an attempt so attempts can be grouped |
| `anchor_compare_attempts` | Every attempt in a task with its verdict |
| `anchor_record_decision` | Records which one you picked |

**No tool merges, commits, pushes, deletes a branch, or writes to `CLAUDE.md`.**
Claude can recommend a winner; you merge it.

## Run your first split test

```bash
anchor split --prompt "freeze the streak when a day is missed" --n 3
```

That creates three branches, one worktree per lane, and prints the exact
instruction to give Claude Code for each. Work them in any order — Anchor
queues a test run when a commit lands on a lane, and opens Compare when all
three have results.

Then, in chat: **"use attempt 2"** — Claude merges it with ordinary git. Nothing
merges without you saying so.

Clean up the losers once you've decided:

```bash
anchor split --cleanup <task_id> --yes
```

## What it writes

Only two things, ever: `<project>/.anchor/` (its database and temporary
worktrees), and a delimited block in `CLAUDE.md` that you approve by hand. It
never edits your source files.

Full documentation is in [`docs/`](docs/README.md).
