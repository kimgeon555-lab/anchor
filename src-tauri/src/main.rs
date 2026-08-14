// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Anchor is one binary with three entry points:
///
///   anchor                      → the desktop app
///   anchor serve --project P    → the MCP server, spoken over stdio
///   anchor split --prompt "…"   → set up N attempt lanes
///
/// `serve` exists as a subcommand rather than something the GUI hosts because
/// an MCP stdio server is *spawned by its client*: Claude Code launches this
/// process and talks to it over the pipe it created. A GUI process has no such
/// pipe. Both entry points share the same SQLite database, which is how the
/// app can show a live feed of calls made to a server it did not start.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        Some("serve") => {
            if let Err(e) = anchor_lib::cli::serve(&args[1..]) {
                eprintln!("anchor serve: {e}");
                std::process::exit(1);
            }
        }
        Some("context") => {
            if let Err(e) = anchor_lib::cli::context(&args[1..]) {
                eprintln!("anchor context: {e}");
                std::process::exit(1);
            }
        }
        Some("split") => {
            if let Err(e) = anchor_lib::cli::split(&args[1..]) {
                eprintln!("anchor split: {e}");
                std::process::exit(1);
            }
        }
        Some("--help") | Some("-h") => print_help(),
        Some("--version") | Some("-V") => println!("anchor {}", env!("CARGO_PKG_VERSION")),
        Some(other) => {
            eprintln!("anchor: unknown command `{other}`\n");
            print_help();
            std::process::exit(1);
        }
        None => anchor_lib::run(),
    }
}

fn print_help() {
    // Installing Anchor does not put it on PATH, so printing a bare `anchor`
    // hands the reader a command that cannot work. Show the path this very
    // binary was launched from — it is always correct, wherever it lives.
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "anchor".into());

    println!(
        "anchor {version}

Local history and comparison for AI coding agents.

USAGE:
  anchor                                  Open the desktop app
  anchor serve --project <path>           Run the MCP server over stdio
  anchor split --prompt <task> [--n 3]    Create N attempt lanes for one task
       [--project <path>] [--cleanup <task_id>]

Anchor is not added to your PATH, so use its full path. This binary is at:
  {exe}

Connect to Claude Code:
  claude mcp add anchor -- \"{exe}\" serve --project <path>
",
        version = env!("CARGO_PKG_VERSION"),
        exe = exe
    );
}
