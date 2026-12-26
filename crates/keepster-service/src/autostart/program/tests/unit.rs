//! The program of a systemd unit.

use super::super::super::systemd_unit;
use super::*;

/// Expect no program to be told of each of `units`.
fn assert_no_unit_program(units: &[&str]) {
    for unit in units {
        assert_eq!(systemd_unit_program(unit.as_bytes()), None, "{unit:?}");
    }
}

#[test]
fn a_systemd_unit_written_for_a_program_names_that_program() {
    for path in UNIX_PATHS {
        let unit = systemd_unit(Path::new(path));

        assert_eq!(
            systemd_unit_program(unit.as_bytes()),
            Some(PathBuf::from(path)),
            "{unit}"
        );
    }
}

#[test]
fn a_unit_that_runs_more_or_other_than_the_program_as_the_daemon_names_none() {
    assert_no_unit_program(&[
        "ExecStart=/usr/bin/env FOO=1 keepster daemon\n",
        "ExecStart=/usr/bin/env /usr/bin/keepster daemon\n",
        "ExecStart=\"/usr/bin/keepster\" daemon --control-path /run/x\n",
        "ExecStart=\"/usr/bin/keepster\"\n",
        "ExecStart=\"/usr/bin/keepster\" run\n",
        "[Service]\nType=simple\n",
    ]);
}

#[test]
fn a_unit_whose_program_is_prefixed_or_not_an_absolute_path_names_none() {
    assert_no_unit_program(&[
        "ExecStart=keepster daemon\n",
        "ExecStart=bin/keepster daemon\n",
        "ExecStart=-/usr/bin/keepster daemon\n",
        "ExecStart=@/usr/bin/keepster daemon\n",
        "ExecStart=:/usr/bin/keepster daemon\n",
        "ExecStart=+/usr/bin/keepster daemon\n",
        "ExecStart=!/usr/bin/keepster daemon\n",
        "ExecStart=!!\"/usr/bin/keepster\" daemon\n",
        "ExecStart=\"-/usr/bin/keepster\" daemon\n",
    ]);
}

#[test]
fn a_unit_with_a_specifier_or_an_escape_keepster_does_not_write_names_none() {
    assert_no_unit_program(&[
        "ExecStart=\"%h/.local/bin/keepster\" daemon\n",
        "ExecStart=\"/home/u/50%/keepster\" daemon\n",
        "ExecStart=%h/.local/bin/keepster daemon\n",
        "ExecStart=/home/%u/keepster daemon\n",
        "ExecStart=\"/usr/bin/a\\x20b\" daemon\n",
        "ExecStart=\"/usr/bin/a\\tb\" daemon\n",
        "ExecStart=/usr/bin/a\\x20b daemon\n",
        "ExecStart='/usr/bin/keepster' daemon\n",
        "ExecStart=/usr/\"bin\"/keepster daemon\n",
        "ExecStart=\"/usr/bin\"/keepster daemon\n",
        "ExecStart=\"/usr/bin/keepster daemon\n",
        "ExecStart=\"/usr/bin/keepster\"daemon\n",
    ]);
}

#[test]
fn a_unit_with_several_or_continued_command_lines_names_none() {
    assert_no_unit_program(&[
        "ExecStart=/usr/bin/keepster daemon\nExecStart=/opt/keepster daemon\n",
        "ExecStart=/usr/bin/keepster daemon\nExecStart=\n",
        "ExecStart=/usr/bin/keepster daemon\n  ExecStart = /opt/keepster daemon\n",
        "Environment=A=1 \\\nExecStart=/usr/bin/keepster daemon\n",
    ]);
}

#[test]
fn a_unit_written_by_hand_with_spaces_around_the_key_names_its_program() {
    for unit in [
        "[Service]\n  ExecStart = /usr/bin/keepster   daemon  \r\n",
        "# ExecStart=/opt/keepster daemon\nExecStart=/usr/bin/keepster daemon\n",
    ] {
        assert_eq!(
            systemd_unit_program(unit.as_bytes()),
            Some(PathBuf::from("/usr/bin/keepster")),
            "{unit:?}"
        );
    }
}

#[test]
fn a_unit_that_is_not_utf_8_names_none() {
    let unit = b"ExecStart=/home/\xff/keepster daemon\n";

    assert_eq!(systemd_unit_program(unit), None);
}
