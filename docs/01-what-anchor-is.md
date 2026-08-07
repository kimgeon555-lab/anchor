# 01 — What Anchor is

## The problem

You ask a coding agent to do something hard. It produces a diff. The diff looks
reasonable. You run it on a second branch and get a *different* reasonable diff.
A third run gives a third one.

Now you have to pick. So you read all three, decide which one you like the look
of, and keep it. That is a guess dressed up as a judgement — you're evaluating
code by how it reads, not by whether it works.

Meanwhile, three weeks later, you find a weird `max(1, ...)` clamp in your
streak logic and have no idea why it's there. Git says "fix streak bug". It does
not say what was tried, what broke, or what the instruction was.

## What Anchor does about it

Three jobs.

### 1. Record

Every file edit an agent makes is stored permanently in a local database,
**tied to the prompt that caused it**.

Anchor gets this from two places:

- **Git history** — every commit becomes a set of edit records.
- **Claude Code session transcripts** — these record the agent's actual tool
  calls, including the exact file each `Edit`/`Write` touched. That means the
  link between "what you asked for" and "what changed on disk" is a *recorded
  fact*, not a guess.

Where a tool call isn't available, Anchor falls back to matching on timestamps
and **tells you it did** — every attribution carries a confidence, and the
inspector says which kind you're looking at.

### 2. Compare

When several branches attempt the same task, Anchor runs your project's test
suite against each one and shows them side by side: the diff, the verdict, and
a one-line summary of how much each attempt actually touched.

The test run happens in a **disposable git worktree**, so your working tree is
never checked out, stashed, or otherwise disturbed.

### 3. Recall

Full-text search over every prompt you ever wrote and every diff ever recorded.
Months later, `⌘K` then `@auth` finds every instruction you gave about
authentication.

## What effect this actually has

Being honest about this, because it's easy to oversell:

**What it genuinely changes:**

- You stop choosing between AI attempts by reading them. You choose by test
  result. That is a real change in decision quality.
- "Why is this line like this?" becomes answerable months later, including for
  code you didn't write and never reviewed closely.
- You can see when an attempt quietly rewrote far more than you asked — the
  per-column summary (`12 files · +840 −310`) makes that obvious at a glance.
- Failed approaches stop being invisible. A rejected attempt still leaves a
  record saying what was tried and what broke.

**What it does not do:**

- It does not make the agent smarter. It observes and measures; it does not
  intervene.
- It does not judge code quality. A passing test suite is the only thing it
  treats as evidence. If your tests are weak, Anchor's verdicts are weak — it
  will faithfully tell you that a bad implementation passed.
- It does not replace review. It tells you which attempt to review, not that
  you can skip reviewing.
- The [agent context](10-agent-context.md) feature writes past failures into
  `CLAUDE.md` so the agent reads them. It is not training, and it does not
  guarantee better output. It just puts the history in front of the model.

## What Anchor is not

- Not an editor. It never modifies your source files.
- Not a git client. It reads history; the only write is the merge you explicitly
  ask for with **Use this**.
- Not a chat interface. It doesn't talk to any agent.
- Not a cloud service. No accounts, no sync, no telemetry, no network calls.
