//! The program in the tray's definitions, read back out of what [`tray`](super::super::tray) writes.

use std::path::PathBuf;

use super::{agent_program, is_whole_windows_path, only_value, quoted_word, undoubled};

/// What a quoted program of an `Exec=` key holds only behind a backslash.
const EXEC_ESCAPED: &str = "\"`$\\";

/// What the desktop entry specification lets no unquoted word of an `Exec=` key hold, whitespace aside.
const EXEC_RESERVED: &str = "\"'\\><~|&;$*?#()`";

/// The tray the LaunchAgent in `plist` starts: the inverse of
/// [`tray::launch_agent`](super::super::tray::launch_agent). `None` when that cannot be told for sure: the
/// plist is binary or not UTF-8, names a `Program` of its own, or has other than one `ProgramArguments` of
/// an absolute path and nothing else.
pub fn tray_agent_program(plist: &[u8]) -> Option<PathBuf> {
    agent_program(plist, &[])
}

/// The tray the command line `command` of a `Run` value starts: the inverse of
/// [`run_command`](super::super::tray::run_command). `None` when that cannot be told for sure: the line is
/// other than one path, quoted or with no space in it, or that path is not absolute or lost characters to a
/// code page.
pub fn run_command_program(command: &str) -> Option<PathBuf> {
    let program = match command.strip_prefix('"') {
        Some(quoted) => quoted.strip_suffix('"')?,
        None => (!command.contains(char::is_whitespace)).then_some(command)?,
    };

    (is_whole_windows_path(program) && !program.contains('"')).then(|| PathBuf::from(program))
}

/// The tray the XDG autostart entry `entry` starts: the inverse of
/// [`desktop_entry`](super::super::tray::desktop_entry). `None` when that cannot be told for sure: the
/// entry is not UTF-8, has other than one `Exec=`, or that is not an absolute path and nothing else, either
/// quoted as that one writes it or bare with nothing to quote; or it holds an escape that one does not
/// write, or a field code.
pub fn desktop_entry_program(entry: &[u8]) -> Option<PathBuf> {
    let value = only_value(std::str::from_utf8(entry).ok()?, "Exec")?.trim();
    let word = match value.strip_prefix('"') {
        Some(quoted) => {
            // The string's own escapes are read before the quoting's, and a backslash is its only one here.
            let quoted = undoubled(quoted, '\\')?;
            let (word, after) = quoted_word(&quoted, EXEC_ESCAPED)?;
            after.is_empty().then_some(word)?
        }
        None => (!value.contains(|character: char| {
            character.is_whitespace() || EXEC_RESERVED.contains(character)
        }))
        .then(|| value.to_owned())?,
    };

    undoubled(&word, '%')
        .filter(|program| program.starts_with('/'))
        .map(PathBuf::from)
}
