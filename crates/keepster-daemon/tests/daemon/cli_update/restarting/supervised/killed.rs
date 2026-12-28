//! An Update that is really killed, while its restart of the daemon is held: what it leaves for the next
//! one, whose recovery [`recovery`](super::recovery) tests from markers written by hand.

use std::process::Stdio;

use super::*;
use crate::cli_lifecycle::signal;
use crate::cli_update::broken_off::MARKER;

#[tokio::test]
async fn an_update_killed_during_the_restart_leaves_its_marker_and_the_way_back() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let systemctl = Systemctl::new(&sandbox, &installation, false);
    systemctl.hold_restarts();
    let up = sandbox.scratch("records").join("up");
    let keepster = coming_up(&up);
    let binaries = [("keepster", keepster.as_str()), NEW[1]];
    let releases = release(&sandbox, "99.0.0", &binaries);
    let before = installation.contents();
    let mut update = installation
        .command(&sandbox, &releases)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("keepster update runs");
    systemctl.restart_begun().await;
    let marker = installation.files.directory.join(MARKER);
    assert!(
        keepster_service::lock_file(&marker).is_err(),
        "it is held while the Update runs"
    );

    signal(update.id().expect("running"), "KILL");
    update.wait().await.expect("it is reaped");

    let said = std::fs::read_to_string(&marker).expect("the marker");
    let said: serde_json::Value =
        serde_json::from_str(said.lines().last().expect("a line")).expect("JSON");
    let suffix = said["suffix"].as_str().expect("a suffix");
    assert_eq!(
        said,
        serde_json::json!({
            "from": INSTALLED,
            "to": "99.0.0",
            "newer": true,
            "suffix": suffix,
            "phase": "replacing",
        })
    );
    let mut left = installation.contents();
    left.remove(MARKER);
    let expected = before
        .iter()
        .map(|(name, content)| (format!("{name}.old-{suffix}"), content.clone()))
        .chain(binaries.map(|(name, content)| (name.to_owned(), content.into())))
        .collect();
    assert_same_files(&left, &expected, "the new files, and the previous ones");
    assert!(keepster_service::lock_file(&marker).is_ok(), "released");

    // What the service manager had begun goes on without the Update, and is ended with the test.
    systemctl.release_restarts();
    eventually("the restart to end", || async {
        let pid = std::fs::read_to_string(&systemctl.pid).ok()?;
        (up.exists() && pid.ends_with('\n')).then_some(())
    })
    .await;
}
