//! The program of a LaunchAgent, the daemon's and the tray's.

use super::super::super::launch_agent;
use super::super::super::tray::launch_agent as tray_launch_agent;
use super::*;

#[test]
fn a_tray_agent_written_for_a_tray_names_that_tray() {
    for path in UNIX_PATHS {
        let plist = tray_launch_agent(Path::new(path));

        assert_eq!(
            tray_agent_program(plist.as_bytes()),
            Some(PathBuf::from(path)),
            "{plist}"
        );
    }
}

/// A plist holding `body` in its dictionary.
fn plist(body: &str) -> String {
    format!("<?xml version=\"1.0\"?>\n<plist version=\"1.0\">\n<dict>\n{body}\n</dict>\n</plist>\n")
}

/// The `ProgramArguments` of a plist, the array holding `array`.
fn arguments(array: &str) -> String {
    format!("<key>ProgramArguments</key>\n<array>{array}</array>")
}

/// The `ProgramArguments` that run `program` as the daemon.
fn daemon(program: &str) -> String {
    arguments(&format!(
        "<string>{program}</string><string>daemon</string>"
    ))
}

/// Expect no program to be told of the plist of each of `bodies`.
fn assert_no_agent_program(bodies: &[String]) {
    for body in bodies {
        let plist = plist(body);

        assert_eq!(launch_agent_program(plist.as_bytes()), None, "{plist}");
    }
}

#[test]
fn a_launch_agent_written_for_a_program_names_that_program() {
    for path in UNIX_PATHS {
        let plist = launch_agent(Path::new(path));

        assert_eq!(
            launch_agent_program(plist.as_bytes()),
            Some(PathBuf::from(path)),
            "{plist}"
        );
    }
}

#[test]
fn an_agent_that_runs_more_or_other_than_the_program_as_the_daemon_names_none() {
    assert_no_agent_program(&[
        arguments("<string>/usr/bin/env</string><string>keepster</string><string>daemon</string>"),
        arguments("<string>/usr/bin/keepster</string>"),
        arguments("<string>/usr/bin/keepster</string><string>run</string>"),
        arguments("<string>/usr/bin/keepster</string><integer>1</integer><string>daemon</string>"),
        arguments("<string>/usr/bin/keepster</string><string>daemon</string><true/>"),
        "<key>ProgramArguments</key>\n<string>/usr/bin/keepster</string>\n<key>Other</key>\n\
         <array><string>/a</string><string>daemon</string></array>"
            .to_owned(),
    ]);
}

#[test]
fn an_agent_whose_program_cannot_be_told_for_sure_names_none() {
    let other = daemon("/opt/keepster");
    assert_no_agent_program(&[
        daemon("keepster"),
        daemon("~/bin/keepster"),
        daemon("/usr/bin/&#107;eepster"),
        daemon("/usr/bin/a & b"),
        daemon("<![CDATA[/usr/bin/keepster]]>"),
        format!("{}\n{other}", daemon("/usr/bin/keepster")),
        format!("<key>Program</key>\n<string>/opt/keepster</string>\n{other}"),
    ]);
}

#[test]
fn a_tray_agent_whose_program_cannot_be_told_for_sure_names_none() {
    let tray = arguments("<string>/usr/bin/keepster-tray</string>");
    for body in [
        arguments("<string>/usr/bin/keepster-tray</string><string>--quiet</string>"),
        arguments("<string>keepster-tray</string>"),
        arguments("<string>/usr/bin/a & b</string>"),
        format!("{tray}\n{tray}"),
        format!("<key>Program</key>\n<string>/opt/keepster-tray</string>\n{tray}"),
    ] {
        let plist = plist(&body);

        assert_eq!(tray_agent_program(plist.as_bytes()), None, "{plist}");
    }
}

#[test]
fn what_a_comment_holds_is_not_what_an_agent_runs() {
    let commented = format!(
        "<!-- {} -->\n{}",
        daemon("/old/keepster"),
        arguments(
            "<string>/usr/bin/keepster</string>\n<!-- as the daemon -->\n<string>daemon</string>"
        ),
    );

    assert_eq!(
        launch_agent_program(plist(&commented).as_bytes()),
        Some(PathBuf::from("/usr/bin/keepster"))
    );
}

#[test]
fn a_binary_or_undecodable_plist_names_none() {
    let binary = b"bplist00\xd1\x01\x02_\x10\x10ProgramArguments\xa2\x03\x04";
    let undecodable = b"<key>ProgramArguments</key><array><string>/\xff</string>\
                        <string>daemon</string></array>";

    assert_eq!(launch_agent_program(binary), None);
    assert_eq!(launch_agent_program(undecodable), None);
}
