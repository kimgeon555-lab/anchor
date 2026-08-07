# 03 — Opening a project

## Opening one

On first launch you get **No project open**. Click **Open project folder** and
pick the root of a project — the folder containing `.git`.

Anchor handles **one project at a time**, deliberately. It reopens the last one
automatically on every subsequent launch.

To switch: **Settings** (the gear at the bottom of the rail) → **Change folder**.

## What happens the moment you open it

In this order:

1. **A database is created** at `<project>/.anchor/anchor.db`.
2. **`.anchor/` is added to `.git/info/exclude`** so the folder never shows up
   in `git status`. This uses `info/exclude`, *not* `.gitignore`, because
   `.gitignore` is a file you own and Anchor does not edit files it doesn't own.
3. **Git history is indexed** — the last 90 days, capped at 2000 commits, across
   **every local branch**, not just the one you have checked out. Each file in
   each commit becomes one edit record. This runs off the UI thread, so the
   window stays responsive on a large repo.
4. **Agent session logs are searched for.** Anchor looks for Claude Code
   transcripts, first at the expected location and then by scanning transcripts
   and matching the working directory each one records. If it finds them, prompts
   get attached to edits.
5. **A file watcher starts**, so edits you make from now on are recorded as they
   happen, before they're committed.

## What it reads

- Your git history (read only, through a library — no git commands that write).
- Claude Code session transcripts, if present, from your user config folder.
- Your project's files, to compute diffs of uncommitted changes.

## What it writes

Exactly two things, ever:

1. **`<project>/.anchor/`** — its own database and temporary test worktrees.
2. **A delimited block in `<project>/CLAUDE.md`** — only if you turn that on
   ([see page 10](10-agent-context.md)), only when you press the button, and
   only between its own markers.

Plus a one-line addition to `.git/info/exclude`.

It never modifies your source files. The single exception is the merge you
explicitly request with **Use this** in Compare, which is an ordinary
`git merge` you asked for.

## If there are no agent logs

You'll see a banner:

> no agent session data found — showing git history only

This is a **supported mode**, not an error. Everything still works; edits simply
have no prompt attached, and the inspector says *No prompt recorded*. Human
commits will always look like this, forever — that's correct.

If your transcripts live somewhere unusual, point at the directory in
**Settings → Agent session logs**, then press **Re-index this project**.

## Removing Anchor from a project

Delete `<project>/.anchor/`. That's the entire footprint. You may also want to
remove the `.anchor/` line from `.git/info/exclude`.
