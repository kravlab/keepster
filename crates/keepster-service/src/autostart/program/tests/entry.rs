//! The program of the tray's XDG autostart entry.

use super::super::super::tray::desktop_entry;
use super::*;

/// Expect no program to be told of the entry of each of `commands`, its `Exec=` lines.
fn assert_no_entry_program(commands: &[&str]) {
    for command in commands {
        let entry = format!("[Desktop Entry]\nType=Application\n{command}\n");

        assert_eq!(desktop_entry_program(entry.as_bytes()), None, "{entry:?}");
    }
}

#[test]
fn an_entry_that_runs_more_or_other_than_one_program_names_none() {
    assert_no_entry_program(&[
        "",
        "Exec=",
        "TryExec=/usr/bin/keepster-tray",
        "Exec=/usr/bin/keepster-tray --quiet",
        "Exec=\"/usr/bin/keepster-tray\" --quiet",
        "Exec=/usr/bin/env keepster-tray",
        "Exec=\"/usr/bin/keepster-tray\"x",
        "Exec=/usr/bin/keepster-tray\nExec=/opt/keepster-tray",
        "Exec=/usr/bin/keepster-tray\n  Exec = /opt/keepster-tray",
    ]);
}

#[test]
fn an_entry_whose_program_is_not_an_absolute_path_names_none() {
    assert_no_entry_program(&[
        "Exec=keepster-tray",
        "Exec=bin/keepster-tray",
        "Exec=\"~/bin/keepster-tray\"",
        "Exec=\"\"",
    ]);
}

#[test]
fn an_entry_with_an_escape_or_a_quoting_keepster_does_not_write_names_none() {
    assert_no_entry_program(&[
        r#"Exec="/usr/bin/a\sb""#,
        r#"Exec="/usr/bin/a\"b""#,
        r#"Exec="/usr/bin/a\\b""#,
        r#"Exec="/usr/bin/a\\\\"#,
        r#"Exec="/usr/bin/a$b""#,
        r#"Exec="/usr/bin/a`b""#,
        r#"Exec="/usr/bin/keepster-tray"#,
        r#"Exec='/usr/bin/keepster-tray'"#,
        r#"Exec=/usr/bin/a\\ b"#,
        r#"Exec=/usr/bin/a\sb"#,
        r#"Exec=/usr/"bin"/keepster-tray"#,
        "Exec=/usr/bin/a$b",
        "Exec=/usr/bin/a;b",
    ]);
}

#[test]
fn an_entry_with_a_field_code_names_none() {
    assert_no_entry_program(&[
        "Exec=\"/home/u/50%/keepster-tray\"",
        "Exec=\"/home/u/%%%f/keepster-tray\"",
        "Exec=/usr/bin/%k",
        "Exec=/usr/bin/keepster-tray %U",
    ]);
}

#[test]
fn an_entry_written_by_hand_with_nothing_to_escape_names_its_program() {
    for entry in [
        "[Desktop Entry]\n# mine\nExec=/usr/bin/keepster-tray\n",
        "[Desktop Entry]\n# Exec=/opt/keepster-tray\n  Exec = /usr/bin/keepster-tray  \r\n",
    ] {
        assert_eq!(
            desktop_entry_program(entry.as_bytes()),
            Some(PathBuf::from("/usr/bin/keepster-tray")),
            "{entry:?}"
        );
    }
}

#[test]
fn an_entry_that_is_not_utf_8_names_none() {
    let entry = b"[Desktop Entry]\nExec=/home/\xff/keepster-tray\n";

    assert_eq!(desktop_entry_program(entry), None);
}

#[test]
fn a_desktop_entry_written_for_a_tray_names_that_tray() {
    for path in UNIX_PATHS.into_iter().chain(["/home/u/a`b/keepster"]) {
        let entry = desktop_entry(Path::new(path));

        assert_eq!(
            desktop_entry_program(entry.as_bytes()),
            Some(PathBuf::from(path)),
            "{entry}"
        );
    }
}
