# 06 — Compare: the reason Anchor exists

Everything else is bookkeeping. This is the view that changes how you decide.

## The situation it's for

You gave an agent a hard task and ran it three times on three branches. You now
have three diffs that all look plausible. Reading them tells you very little,
because a confident wrong implementation reads exactly like a correct one.

## Getting attempts to compare

Anchor considers several branches to be attempts at one **task** when their
originating prompts are near-identical and they were created within a couple of
hours of each other.

Both halves of that are heuristics and both will occasionally be wrong, so you
can override it: assign an attempt to a different task, or split one off, and
Anchor keeps your grouping.

If nothing is grouped yet you'll see:

> no multi-attempt tasks yet — run an agent on the same task across two branches
> to compare them here.

## The columns

Up to **three** side by side. More than three attempts collapses into a selector
strip at the top so you can choose which three to show — four or five columns
stops being readable, so Anchor refuses to render them.

Each column has a sticky header with:

- **The branch name.**
- **The verdict** — `6/6` in green, `4/6 · test_streaks` in red, `flaky`, or
  `unknown` in grey. The first failing test name is shown inline, because
  *which* test broke is usually the whole story.
- **A one-line change summary** — `6 files · +19 −10`.

That summary line is worth more attention than it looks. It's how you notice
that one attempt quietly rewrote half the codebase to make a test pass.

Below the header, the full diff for that branch.

## Working across columns

- **Synchronised scrolling** is on by default — scroll one column and the others
  follow, so equivalent regions stay lined up. Uncheck **sync scroll** to move
  them independently.
- **Run tests** on any column ([page 07](07-running-tests.md)). The verdict
  updates by itself the moment the run finishes.
- **Output** shows the raw test output for that column. Reach for this when a
  result looks wrong — a worktree failing for environmental reasons looks
  identical to a real failure until you read the output.

## Choosing a winner

**Use this** appears when you hover a column (or tab to it). It's deliberately
hidden until then: three permanent buttons of equal weight compete for your
attention and make the choice feel arbitrary.

Clicking it:

1. Checks your working tree is clean. **If you have uncommitted changes it
   refuses** and tells you to commit or stash. A merge you can't back out of is
   worse than no merge.
2. Runs `git merge --no-ff <branch>` into your current branch.
3. **On any conflict, runs `git merge --abort`** and reports it. Your tree is
   left exactly as it was — never half-merged.
4. Records the decision, so months later you can see not just what you kept but
   what you rejected.

**The other branches are left completely alone.** Anchor never deletes a branch;
that's your call, with your own tooling.
