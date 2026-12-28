//! `keepster install` without a graphical session, as over SSH: no tray is ended or started, and what is
//! said of one that runs on.

use std::process::Output;

use super::*;

/// Run `keepster install` in `sandbox` without a graphical session and without the variables in `unset`,
/// beside a unit that reads as installed and a daemon that answers, so that nothing but the tray could keep
/// the install from being done.
async fn install_without_a_session(
    sandbox: &Sandbox,
    installation: &Installation,
    unset: &[&str],
) -> Output {
    installed_unit(sandbox);
    let _daemon = sandbox.daemon().await;
    let control_path = sandbox.control_path();
    let control_path = control_path.to_str().expect("UTF-8");
    let mut install = installation.command(sandbox, &["--control-path", control_path, "install"]);
    install.env_remove("DISPLAY");
    for name in unset {
        install.env_remove(name);
    }

    install.output().await.expect("keepster install runs")
}

#[tokio::test]
async fn without_a_graphical_session_install_says_a_running_tray_goes_on_as_the_previous_release() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, false).await;

    let run = install_without_a_session(&sandbox, &installation, &[]).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(old.try_wait().expect("its status").is_none(), "it runs on");
    assert_eq!(
        pid_lock_holder(&tray_lock(&sandbox)),
        PidLockHolder::Held { pid: Some(old_pid) }
    );
    assert_eq!(started(&sandbox), [old_pid], "no new tray was started");
    let stdout = text(&run.stdout);
    assert!(
        stdout.contains(&format!(
            "installed {}; there is no graphical session now, so no tray was started; one already \
             running was left alone, and goes on as the previous release until it is quit\n",
            sandbox.tray_entry().display()
        )),
        "{stdout}"
    );
}

#[tokio::test]
async fn without_a_graphical_session_install_leaves_a_tray_not_running_to_the_next_login() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);

    let run = install_without_a_session(&sandbox, &installation, &[]).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_eq!(started(&sandbox), [], "no tray was started");
    let stdout = text(&run.stdout);
    assert!(
        stdout.contains(&format!(
            "installed {}; there is no graphical session now, so the tray starts at the next \
             graphical login\n",
            sandbox.tray_entry().display()
        )),
        "{stdout}"
    );
}

#[tokio::test]
async fn without_a_graphical_session_or_a_runtime_directory_install_cannot_tell_of_a_running_tray()
{
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let (mut old, old_pid) = old_tray(&sandbox, false).await;

    let run = install_without_a_session(&sandbox, &installation, &["XDG_RUNTIME_DIR"]).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(old.try_wait().expect("its status").is_none(), "it runs on");
    assert_eq!(started(&sandbox), [old_pid], "no new tray was started");
    let stdout = text(&run.stdout);
    assert!(
        stdout.contains("whether a tray is running could not be told"),
        "{stdout}"
    );
}
