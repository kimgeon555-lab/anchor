# 04 — The interface

Every view uses the same four-panel shell. It never changes shape, so the thing
you're looking for is always in the same place.

```
┌────┬──────────────┬─────────────────────┬──────────────┐
│ 48 │   240px      │      flexible       │    300px     │
│ px │   sidebar    │      canvas         │   inspector  │
│rail│  (file tree) │  (the active view)  │  (detail)    │
└────┴──────────────┴─────────────────────┴──────────────┘
```

There is **no top bar**. Search lives in the command palette instead, which buys
back 40px of vertical space on every screen.

## The rail (far left)

Three views, plus settings pinned at the bottom. Icons only — hover for a name.

| Icon | View | What it's for |
|---|---|---|
| Folder | **Files** | Every indexed file as a sortable list |
| Dots on a line | **Timeline** | One file's full edit history |
| Two columns | **Compare** | Attempts at the same task, side by side |
| Gear | **Settings** | Project, test command, agent context, dev tools |

## The sidebar

Your project's file tree, built from files that actually have recorded edits —
not every file on disk. Sorted with folders first, then alphabetically.

Each row has a **6px status dot** and an edit count. Click a file to open its
timeline; click a folder to fold it.

Collapse the whole sidebar with **`⌘B`** / **`Ctrl+B`**.

## Reading the dots

This is the single most important convention in the app. **Colour only ever
means one of four things** — nothing else in Anchor is coloured.

| Dot | State | Meaning |
|---|---|---|
| 🟢 filled green | pass | The most recent test run covering this passed |
| 🔴 filled red | fail | The most recent run failed |
| ⚪ hollow ring | **flaky** | The same command on the same commit gave different results |
| ⚫ filled grey | no data | Nothing has been tested here |

The hollow ring matters. A flaky result is deliberately **not** shown as a pass
or a fail, because pretending a coin-flip is a verdict is worse than admitting
you don't know.

On a folder, the worst state of anything inside it wins — a folder never looks
healthier than its contents.

## The inspector

Detail for whatever is selected, and it is never blank. With nothing selected it
shows a quiet placeholder rather than empty space.

At the bottom, always: **last sync time** and **number of edits indexed**.

## Keyboard

| Shortcut | Does |
|---|---|
| `⌘K` / `Ctrl+K` | Open the command palette |
| `⌘B` / `Ctrl+B` | Collapse or restore the sidebar |
| `←` `→` | Move between edits on the timeline |
| `Alt+↓` `Alt+↑` | Jump to the next/previous hunk in a diff |
| `↑` `↓` | Move through palette results |
| `Enter` | Accept the highlighted palette result |
| `Esc` | Close the palette |

Every interactive element has a visible focus ring, so the whole app is usable
without a mouse.
