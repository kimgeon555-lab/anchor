# 05 — Timeline: the history of a file

Click any file in the sidebar. This is the view you'll use most.

## The strip

A horizontal line with one dot per edit, **oldest on the left, newest on the
right**. Dot colour is the pass/fail/flaky/no-data convention from
[page 04](04-the-interface.md). The dates at each end tell you the span.

The newest edit is selected by default, because "what just happened to this
file?" is the question people arrive with.

**Selection is drawn as an outline around the dot, never a size change.** If the
selected dot grew, every other dot on the line would shift and you'd lose your
place while arrow-keying through history. This is deliberate.

Move with **`←`** and **`→`**, or click a dot directly. Hover shows the
timestamp and the line counts.

## The diff

Below the strip, the diff for the selected edit.

- Added lines in green, removed lines in red, context in grey.
- **Word-level highlighting** inside changed lines: where a removed line and its
  replacement can be paired up, the words that actually differ are picked out
  with a stronger tint. So `max(1, round(user.streak * ease))` versus
  `round(user.streak * ease)` shows you `max(1, ` and `)` — not two whole lines
  you have to diff in your head.
- Runs of different lengths are deliberately **not** paired. Guessing an
  alignment across mismatched runs produces noise that reads like signal.
- **`Alt+↓`** / **`Alt+↑`** jump between hunks, which is how you move through a
  long diff without scrolling.

Git metadata lines (`index abc123..def456`, `new file mode`, and so on) are
stripped — the inspector already tells you the commit.

## The inspector, for a selected edit

| Field | What it tells you |
|---|---|
| **Prompt** | The instruction that caused this edit, plus a confidence line |
| **Tests** | The verdict for this edit, or *no test data* |
| **Agent** | Which agent made it, or *not an agent edit* |
| **File** | Path, relative to the project root |
| **Changed** | `+3 −1` |
| **When** | Timestamp |
| **Commit** | Short SHA and branch, if it landed in a commit |

## Reading the confidence line

Under the prompt you'll see one of these. They mean genuinely different things:

- **"attributed from a recorded tool call"** — certain. The agent's transcript
  literally records an `Edit` to this exact file. This is a fact.
- **"likely — same file, 75% confidence"** — the file matches a recorded tool
  call, but the timing is loose enough to be worth flagging.
- **"uncertain — timestamp only, 35% confidence"** — no tool call was available,
  so this edit was matched to the nearest preceding prompt in the same session.
  **Treat this as a hint, not a fact.** It's frequently wrong for commits made
  long after the work.
- **"No prompt recorded"** — no agent involved. Every human commit looks like
  this and always will.

The correlation window for the timestamp fallback is configurable in Settings
(default 10 minutes).

## Empty states

- No file selected → *"Choose a file in the sidebar…"*
- File with no history → *"No edits recorded for this file yet — edits appear
  here once an agent or a commit touches it."*
