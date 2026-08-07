# 08 — Search: the command palette

Press **`⌘K`** / **`Ctrl+K`** anywhere.

There's one palette rather than several competing shortcuts. Which thing you're
searching is decided by a **prefix character**.

| Type | Searches | Example |
|---|---|---|
| *(nothing)* | File paths | `streaks` |
| `>` | Commands | `>graph` |
| `@` | **Prompt text** | `@auth` |
| `#` | **Diff contents** | `#max(1,` |

`↑` `↓` move, `Enter` opens, `Esc` closes. Eight results are shown at a time.

## `@` — searching what you asked for

This is the one that earns its keep months later.

`@auth` finds every prompt you ever wrote mentioning auth, across every session,
with the date. Not commit messages — the actual instruction you typed.

It's a full-text index with stemming, so `@scheduling` will also match
"schedule" and "scheduled". Two-character minimum.

## `#` — searching what changed

`#` searches the *content of diffs*. Use it when you remember a line of code but
not where it lives or when it appeared: `#astimezone`, `#BATT_LOW_MV`.

Results show the file and a snippet; selecting one jumps to that file.

## `>` — commands

Jump between views, and **re-index this project** to force a fresh read of git
history and session logs.

## When search finds nothing

If `@` or `#` returns nothing you expected to be there, the index may be stale.
The index rebuilds after every git sync and every session ingest. To force it:
`>` → **Re-index this project**, or Settings → **Re-index this project**.
