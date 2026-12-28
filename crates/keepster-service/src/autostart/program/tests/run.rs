//! The program of the tray's `Run` value.

use super::super::super::tray::run_command;
use super::*;

#[test]
fn a_run_value_that_runs_more_or_other_than_one_whole_path_names_none() {
    for command in [
        "",
        r#""""#,
        r#""C:\k\keepster-tray.exe" --quiet"#,
        r"C:\k\keepster-tray.exe --quiet",
        r"C:\Program Files\k\keepster-tray.exe",
        r#""C:\k\a.exe" "C:\k\b.exe""#,
        r#""C:\k\keepster-tray.exe"#,
        r#"C:\k\keepster-tray.exe""#,
        "keepster-tray.exe",
        r#""%LOCALAPPDATA%\k\keepster-tray.exe""#,
        r#""\k\keepster-tray.exe""#,
        r#""C:\Users\?\keepster-tray.exe""#,
    ] {
        assert_eq!(run_command_program(command), None, "{command:?}");
    }
}

#[test]
fn a_run_value_written_by_hand_without_quotes_or_spaces_names_its_tray() {
    assert_eq!(
        run_command_program(r"C:\k\keepster-tray.exe"),
        Some(PathBuf::from(r"C:\k\keepster-tray.exe"))
    );
}

#[test]
fn a_run_value_written_for_a_tray_names_that_tray() {
    // No file of Windows holds a `"`, which that value therefore does not escape.
    for path in [
        r"C:\Program Files\Keepster\keepster-tray.exe",
        r"D:\a & b 'd' $HOME \100% %\keepster-tray.exe",
        r"c:/users/u x/ключ\keepster-tray.exe",
        r"\\server\share\keepster-tray.exe",
    ] {
        let command = run_command(Path::new(path));

        assert_eq!(
            run_command_program(&command),
            Some(PathBuf::from(path)),
            "{command}"
        );
    }
}
