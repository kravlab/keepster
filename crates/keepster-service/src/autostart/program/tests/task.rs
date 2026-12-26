//! The program of a Scheduled Task.

use super::super::super::scheduled_task;
use super::*;

/// Paths of Windows holding what a definition has to escape, and a `"`, which no file of it has.
const WINDOWS_PATHS: [&str; 4] = [
    r"C:\Program Files\Keepster\keepster.exe",
    r"D:\a & b <c> &amp; 'd' \100% %\keepster.exe",
    r#"c:/users/u "x"/ключ\keepster.exe"#,
    r"\\server\share\keepster.exe",
];

/// The arguments the daemon is run with.
const AS_DAEMON: &str = "<Arguments>daemon</Arguments>";

/// `text` as `schtasks` may write it: UTF-16, its bytes in the order `bytes` gives, after that order's
/// mark.
fn utf_16(text: &str, bytes: fn(u16) -> [u8; 2]) -> Vec<u8> {
    std::iter::once(0xFEFF)
        .chain(text.encode_utf16())
        .flat_map(bytes)
        .collect()
}

/// A task definition whose actions are `actions`.
fn task(actions: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n<Task>\n<Actions>{actions}</Actions>\n</Task>\n"
    )
}

/// The action that runs `command` with `arguments`.
fn exec(command: &str, arguments: &str) -> String {
    format!("<Exec>\n<Command>{command}</Command>\n{arguments}\n</Exec>")
}

/// Expect no program to be told of the task of each of `actions`.
fn assert_no_task_program(actions: &[String]) {
    for actions in actions {
        let task = task(actions);

        assert_eq!(scheduled_task_program(task.as_bytes()), None, "{task}");
    }
}

#[test]
fn a_task_written_for_a_program_names_that_program() {
    for path in WINDOWS_PATHS {
        let task = scheduled_task(Path::new(path), r"DOMAIN\u");

        for read in [
            task.clone().into_bytes(),
            utf_16(&task, u16::to_le_bytes),
            utf_16(&task, u16::to_be_bytes),
        ] {
            assert_eq!(
                scheduled_task_program(&read),
                Some(PathBuf::from(path)),
                "{task}"
            );
        }
    }
}

#[test]
fn a_task_that_runs_more_or_other_than_the_program_as_the_daemon_names_none() {
    let daemon = exec(r"C:\k\keepster.exe", AS_DAEMON);
    assert_no_task_program(&[
        exec(r"C:\k\keepster.exe", ""),
        exec(r"C:\k\keepster.exe", "<Arguments>daemon --x</Arguments>"),
        exec(
            r"C:\k\env.exe",
            r"<Arguments>C:\k\keepster.exe daemon</Arguments>",
        ),
        format!("{daemon}\n{}", exec(r"C:\other\keepster.exe", AS_DAEMON)),
        format!("{}\n{daemon}", exec(r"C:\other\first.exe", "")),
    ]);
}

#[test]
fn a_task_whose_command_is_not_an_absolute_path_that_came_through_whole_names_none() {
    assert_no_task_program(&[
        exec("keepster.exe", AS_DAEMON),
        exec(r"bin\keepster.exe", AS_DAEMON),
        exec(r"\keepster.exe", AS_DAEMON),
        exec("C:keepster.exe", AS_DAEMON),
        exec(r"%LOCALAPPDATA%\k\keepster.exe", AS_DAEMON),
        exec(r#""C:\k\keepster.exe""#, AS_DAEMON),
        exec(r"C:\Users\?\keepster.exe", AS_DAEMON),
        exec("C:\\Users\\\u{FFFD}\\keepster.exe", AS_DAEMON),
    ]);
}

#[test]
fn what_a_comment_holds_is_not_what_a_task_runs() {
    let actions = format!(
        "<!-- {} -->\n{}",
        exec(r"C:\old\keepster.exe", AS_DAEMON),
        exec(r"C:\k\keepster.exe", AS_DAEMON),
    );

    assert_eq!(
        scheduled_task_program(task(&actions).as_bytes()),
        Some(PathBuf::from(r"C:\k\keepster.exe"))
    );
}

#[test]
fn a_task_in_neither_encoding_names_none() {
    let daemon = task(&exec(r"C:\k\keepster.exe", AS_DAEMON));
    let mut halved = utf_16(&daemon, u16::to_le_bytes);
    halved.pop();
    let mut console = daemon.into_bytes();
    let at = console
        .windows(2)
        .position(|pair| pair == br"k\")
        .expect("the path");
    console[at] = 0x82;

    assert_eq!(scheduled_task_program(&halved), None);
    assert_eq!(scheduled_task_program(&console), None);
}
