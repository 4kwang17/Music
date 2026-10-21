//! The YouTube tab: the download tools, running yt-dlp, and the download queue.
#![allow(dead_code)] // TEMP: the download queue (Task 5) uses these

use std::path::Path;
use std::process::Command;

pub mod naming;
pub mod tools;
pub mod ytdlp;

/// A command for one of the tools, without a console window flashing up
/// (the app is a windowed program).
pub fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
