# 10 — Agent context (writing to CLAUDE.md)

This is the only feature that writes to a file you own, so it's the most
carefully fenced thing in the app.

**It is off by default.** Turn it on in Settings → Agent context.

## What it does

Anchor generates a short summary of past *failed* attempts and writes it into a
delimited block in your project's `CLAUDE.md` — the file coding agents read for
project context.

```markdown
<!-- anchor:start — generated, do not edit by hand -->
## Past attempts on this codebase
- memora/streaks.py — an attempt to freeze the streak when a day is missed broke test_streaks, test_tz_rollover.
- hollow/save_system.py — an attempt to version save files broke test_migrate_v1.
<!-- anchor:end -->
```

One line per file, most recent first, capped at **15 lines**. Past that it stops
helping and starts crowding out everything else in the file.

## What effect this actually has

Being precise, because this is the easiest feature in the app to oversell:

**What it does:** puts a short record of what has already been tried and failed
into the context the agent reads before it starts work.

**What it does not do:**

- It does **not** train, fine-tune, or change the model in any way.
- It does **not** guarantee better output. The model may read it and still make
  the same mistake.
- It is **not** memory or learning. It is a text file the agent happens to read.

The realistic benefit is narrow but genuine: an agent that can see "an attempt
using raw ease multiplication broke test_streaks" is less likely to hand you
that exact approach a fourth time. That's it. Anchor's UI says as much in plain
language, and deliberately avoids words like "learning".

## The safety rules

1. **Off by default.** The Apply button stays disabled until you enable the
   setting.
2. **Never automatic.** It only ever writes when you press **Apply to
   CLAUDE.md**. An agent context file that silently mutates underneath you is
   hostile — you'd never be sure what the agent was actually reading.
3. **Only between the markers.** Everything you wrote by hand is preserved
   exactly, byte for byte. Anchor replaces the region between `anchor:start` and
   `anchor:end` and nothing else.
4. **Preview first.** **Preview context** shows you the exact block before
   anything is written.
5. **Creating the file is called out.** If `CLAUDE.md` doesn't exist, the
   preview says so explicitly before you commit to creating it.
6. **If the markers are missing**, the block is appended at the end. If they're
   present but malformed (end before start), Anchor leaves the file completely
   alone rather than guessing.

## Summarisation

Summaries are generated **locally from a template**. No network calls, no model
involved.

The original design allowed an optional LLM-based summariser. It was left out
rather than shipped as an unused network path in an app whose first principle is
that nothing leaves your machine. If it's ever added it will be off by default
and will show you exactly what would be sent before sending it.

## Keeping it current

The block reflects the failures Anchor knew about when you pressed the button.
Press it again after new test runs to refresh it. Nothing updates on its own.
