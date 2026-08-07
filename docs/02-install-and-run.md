# 02 — Install and run

## What you need

| Requirement | Why | Check |
|---|---|---|
| Node.js 18+ | Builds the interface | `node --version` |
| Rust (stable) | Builds the backend | `cargo --version` |
| A C toolchain | Rust needs a linker. On Windows that's **Visual Studio Build Tools** with the "Desktop development with C++" workload | `where link.exe` |
| `git` on your PATH | Anchor shells out to `git` for worktrees | `git --version` |
| WebView2 | The window itself. Built into Windows 11 | — |

`git` is not optional. Reading history uses a library, but creating and removing
the throwaway worktrees for test runs uses the real `git` binary, because the
library's worktree support is unreliable.

## Run it

From the project folder:

```bash
npm install
```

```bash
npm run app
```

The first build compiles a few hundred Rust crates and takes several minutes.
Later runs start in seconds because the build is cached.

This is a **development build**. It stays running in your terminal, and editing
anything under `src-tauri/` recompiles and restarts the window automatically.

## Build a standalone app

```bash
npm run app:build
```

This produces an installer and a standalone `.exe` under
`src-tauri/target/release/`. It takes considerably longer than the dev build
because it compiles with optimisation and link-time optimisation.

## Where Anchor keeps its own settings

`%APPDATA%\dev.anchor.app\config.json`

That file holds the last project you opened, your test command, and the
correlation window. Deleting it resets Anchor to a first-run state; it does not
touch any project data.

## Stopping it

Close the window, or press `Ctrl+C` in the terminal running `npm run app`.
Closing the window ends the dev session too.
