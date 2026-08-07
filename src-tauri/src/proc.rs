//! Spawning child processes without flashing a console window.
//!
//! On Windows every `Command::spawn` from a GUI app pops a console window for
//! the lifetime of the child. The lane watcher polls git every few seconds, so
//! without this the user gets a black window blinking on their screen forever.
//! CREATE_NO_WINDOW suppresses it; output is captured through pipes either way.

use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Every process Anchor starts must go through here.
pub fn quiet(mut cmd: Command) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Convenience for the common case: a command by name.
pub fn command(program: &str) -> Command {
    quiet(Command::new(program))
}
