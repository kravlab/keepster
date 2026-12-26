//! What `keepster uninstall` removes of the runtime directory, and what it leaves to what still runs.

use super::text;
use crate::cli_lifecycle::Sandbox;

/// The runtime directory a daemon and a tray of this sandbox leave behind, with nothing holding it.
fn left_runtime_directory(sandbox: &Sandbox) -> std::path::PathBuf {
    let runtime = sandbox
        .control_path()
        .parent()
        .expect("the runtime directory")
        .to_path_buf();
    std::fs::create_dir_all(&runtime).expect("the runtime directory");
    for name in [
        "daemon.sock",
        "ui-token",
        keepster_service::PID_FILE,
        keepster_service::TRAY_PID_FILE,
    ] {
        std::fs::write(runtime.join(name), b"left").expect("a leftover");
    }
    runtime
}

#[tokio::test]
async fn uninstall_removes_the_runtime_directory() {
    let sandbox = Sandbox::new();
    let runtime = left_runtime_directory(&sandbox);

    let run = sandbox.run(&["uninstall"]).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(!runtime.exists(), "nothing of a daemon's start is left");
    assert!(
        text(&run.stdout).contains(&format!("removed {}", runtime.display())),
        "{}",
        text(&run.stdout)
    );
}

#[tokio::test]
async fn uninstall_leaves_the_lock_of_a_tray_still_running() {
    // A tray running now goes on until its session ends; unlinking its lock would let a second one start
    // beside it.
    let sandbox = Sandbox::new();
    let runtime = left_runtime_directory(&sandbox);
    let tray = keepster_service::lock_pid_file(&runtime.join(keepster_service::TRAY_PID_FILE))
        .expect("the tray's lock");

    let run = sandbox.run(&["uninstall"]).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(runtime.join(keepster_service::TRAY_PID_FILE).exists());
    for gone in ["daemon.sock", "ui-token", keepster_service::PID_FILE] {
        assert!(!runtime.join(gone).exists(), "{gone} is left");
    }
    drop(tray);
}

#[tokio::test]
async fn uninstall_leaves_the_runtime_directory_of_a_daemon_still_running() {
    // One no service manager started, which no unit removal stops: its socket and its lock are its own.
    let sandbox = Sandbox::new();
    let _bare = sandbox.daemon().await;

    let run = sandbox.run(&["uninstall"]).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(
        keepster_service::daemon_answers(&sandbox.control_path()),
        "the daemon still answers"
    );
}
