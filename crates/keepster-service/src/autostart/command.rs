//! Running the commands of the platform's service manager.

use std::process::{Command, Stdio};

use super::ServiceError;

/// Run `program` with `args`, failing with what it wrote to standard error when it does not succeed.
///
/// No shell: every argument is passed as it is. The command stays in the terminal's process group: one
/// that asks for a password there, as `loginctl` may, could not read it from a background group.
pub(super) fn run(step: &str, program: &str, args: &[&str]) -> Result<(), ServiceError> {
    finish(Command::new(program), step, program, args)
}

/// [`run`], in a process group of its own, so that the `SIGINT` or console event a terminal sends to the
/// whole of its foreground group on Ctrl-C does not reach the command. For what an interrupt must not
/// break off: a killed restart reads as refused, although the new daemon may already have been started.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
pub(super) fn run_in_own_group(
    step: &str,
    program: &str,
    args: &[&str],
) -> Result<(), ServiceError> {
    let mut command = Command::new(program);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }

    finish(command, step, program, args)
}

/// Run `command`, which is that of `program`, with `args` to its end, as [`run`] says.
fn finish(
    mut command: Command,
    step: &str,
    program: &str,
    args: &[&str],
) -> Result<(), ServiceError> {
    let output = command
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| ServiceError::new(step, format!("`{program}` could not run: {error}")))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let said = if said.is_empty() {
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    } else {
        said
    };

    Err(ServiceError::new(
        step,
        format!(
            "`{program} {}` exited with {}{}",
            args.join(" "),
            output.status,
            if said.is_empty() {
                String::new()
            } else {
                format!(": {said}")
            }
        ),
    ))
}
