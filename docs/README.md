# Anchor — documentation

Anchor is a local desktop app that watches AI coding agents work on your
codebase, records everything they do permanently, and shows you **which attempt
actually worked** — measured by test results, not by reading diffs.

It runs entirely on your machine. Nothing is uploaded, there are no accounts,
and there is no telemetry.

## Start here

| # | Page | Read it when |
|---|------|--------------|
| 01 | [What Anchor is](01-what-anchor-is.md) | You want to know what problem it solves and what effect it actually has |
| 02 | [Install and run](02-install-and-run.md) | You want to get it open |
| 03 | [Opening a project](03-opening-a-project.md) | You want to know exactly what it reads and writes |
| 04 | [The interface](04-the-interface.md) | You want the layout and every keyboard shortcut |
| 05 | [Timeline — the history of a file](05-timeline.md) | You want "why did this line change?" |
| 06 | [Compare — the reason it exists](06-compare.md) | You ran an agent 3 times and don't know which to keep |
| 07 | [Running tests](07-running-tests.md) | You want the verdicts to be real |
| 08 | [Search](08-search.md) | You want to find a prompt you wrote a month ago |
| 10 | [Agent context](10-agent-context.md) | You want past failures fed back to the agent |
| 11 | [How it works](11-how-it-works.md) | You want the data model and the privacy story |
| 12 | [Troubleshooting](12-troubleshooting.md) | Something looks wrong |

## The 60-second version

1. Open a project folder. Anchor reads its git history and, if you've used
   Claude Code there, the session transcripts.
2. Click a file. You get every edit ever made to it, oldest to newest, each one
   showing **the prompt that caused it**.
3. When you've run an agent on the same task across several branches, open
   **Compare**. Anchor runs your test suite against each branch in an isolated
   git worktree and shows the verdicts side by side.
4. Click **Use this** on the winner. It merges. The others are left alone.

The point is step 3. Three AI attempts at the same task all look plausible when
you read them. Only the tests tell you which one is right.
