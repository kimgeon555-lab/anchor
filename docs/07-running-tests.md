# 07 — Running tests

The verdicts are only worth anything if the runs are real. Here's exactly how
they happen.

## Choosing the command

Anchor guesses one by inspecting your project:

| Found | Guess |
|---|---|
| `package.json` with a `test` script | `npm run test` |
| `pytest.ini` / `tox.ini` | `pytest -q` |
| `pyproject.toml` mentioning pytest | `pytest -q` |
| `Cargo.toml` | `cargo test` |
| `go.mod` | `go test ./...` |
| `Makefile` with a `test:` target | `make test` |

The guess is shown in **Settings → Test command** and you can replace it with
anything. **Anchor never runs a command you haven't seen.** If the field is
empty and nothing was detected, nothing runs.

## Isolation

Tests do **not** run in your working tree. For each run Anchor:

1. Creates a throwaway git worktree at `.anchor/worktrees/<branch>/` using
   `git worktree add --detach`.
2. Runs your command with that worktree as the working directory.
3. Removes the worktree.

`--detach` means the branch is checked out *by commit*, so a branch that's
already checked out somewhere doesn't cause a conflict. Your own tree is never
checked out, stashed, or touched.

Cleanup runs whether the tests passed, failed, timed out, or you cancelled. If
git refuses to remove the worktree because a process still holds a file open,
Anchor deletes the directory and prunes. **No orphaned worktrees.**

## Dependencies are not installed for you

This is the thing that will surprise you first.

A fresh worktree shares the repository's objects but **not** its `node_modules`,
`.venv`, build cache, or environment variables. So a Node or Python project will
usually fail its first worktree run for entirely environmental reasons — missing
modules, not broken code.

Anchor does not auto-install anything, because silently running an installer in
the background is the kind of thing a tool should never do. It reports the
failure and keeps the raw output so you can tell the two cases apart.

Practical options: use a test command that provisions what it needs, or point
Anchor at a stack whose test runner doesn't need a separate install step.

## Execution

- **Timeout** — 5 minutes by default, configurable.
- **Concurrency** — two runs at a time. Comparing three attempts on a
  five-minute suite is a fifteen-minute wait otherwise; two at once keeps the
  machine usable. Queued runs show as `queued`.
- **Cancel** — the button appears while a run is in flight and kills the whole
  process tree, not just the shell. On Windows that's `taskkill /T`, because
  Windows has no process groups and a plain kill would orphan the children.
- **Progress** — the column header shows `preparing` then `running`. The UI
  never blocks.

## Reading the results

Anchor parses pytest, jest/vitest, and `cargo test` output for pass/fail/skip
counts and failing test names.

If **no parser matches**, it falls back to the exit code alone: zero is a pass,
non-zero is a fail, and the counts are reported as **unknown** — shown as
`passed · counts unknown`. It will never invent a `0/0` to fill the gap.

## Flaky detection

If the same command on the same commit produces a different result than last
time, the run is marked **flaky** and drawn as a hollow dot — a third state,
never a clean pass or fail.

You need at least two runs of the same commit for this to trigger. It is worth
doing deliberately when a verdict surprises you.
