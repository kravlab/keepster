//! `keepster update` of a daemon whose autostart is installed: restarted and confirmed, or the Update
//! undone. The service manager is a stand-in `systemctl` that stops and starts a daemon as systemd does.
//! Linux only, for the systemd unit.

use std::path::{Path, PathBuf};

use axum::Router;
use axum::routing::get;
use keepster_api::VersionInfo;
use keepster_service::{Pid, PidLockHolder, pid_lock_holder};
use tokio::net::UnixListener;
use tokio::process::Child;

use super::{Installation, assert_new};
use crate::cli_lifecycle::{Sandbox, eventually, json};
use crate::cli_service::tray_replacement::{Detached, old_tray, started, tray_lock};
use crate::cli_service::{installed_unit_running, text};
use crate::cli_update::INSTALLED;
use crate::cli_update::fixture::{NEW, assert_same_files, release};
use crate::jobs::install_script;

mod interrupted;
mod killed;
mod program;
mod recovery;
mod restarts;

/// A stand-in `systemctl` whose unit is installed and runs `<bin>/keepster daemon`. What it started last
/// is killed when this is dropped.
struct Systemctl {
    /// Its calls, one per line.
    calls: PathBuf,
    /// The pid of the unit's daemon.
    pid: PathBuf,
    /// Where the files that hold or refuse its `restart` are (see [`restarts`]).
    records: PathBuf,
}

impl Systemctl {
    /// Install the unit in `sandbox`, and the stand-in on the `PATH` of `installation`. `restart` ends the
    /// unit's daemon, waits until it is gone and starts another. With `start_limit`, as systemd's of a
    /// unit that keeps failing, it does so once, and is then refused until `reset-failed`.
    fn new(sandbox: &Sandbox, installation: &Installation, start_limit: bool) -> Self {
        installed_unit_running(sandbox, &installation.program.keepster);
        let records = sandbox.scratch("records");
        let calls = records.join("systemctl");
        let pid = records.join("daemon-pid");
        let limited = records.join("start-limit-hit");
        install_script(
            &sandbox.scratch("stubs").join("systemctl"),
            &format!(
                "#!/bin/sh\n\
                 [ \"$1\" = --version ] && exit 0\n\
                 echo \"$*\" >> '{calls}'\n\
                 case \"$2\" in\n\
                 reset-failed) rm -f '{limited}' ;;\n\
                 restart)\n\
                 if [ -e '{records}/hold' ]; then\n\
                 : > '{records}/begun'\n\
                 # Bounded, so that a test that failed leaves nothing waiting.\n\
                 for _ in $(seq 200); do [ -e '{records}/released' ] && break; sleep 0.05; done\n\
                 fi\n\
                 if rm '{records}/refuse' 2>/dev/null; then echo 'It is refused.' >&2; exit 1; fi\n\
                 if [ -e '{limited}' ]; then\n\
                 echo 'Start request repeated too quickly.' >&2\n\
                 exit 1\n\
                 fi\n\
                 {limit}\n\
                 old=$(cat '{pid}' 2>/dev/null)\n\
                 if [ -n \"$old\" ] && kill \"$old\" 2>/dev/null; then\n\
                 # One that ended may stay as a zombie until whoever started it reaps it.\n\
                 while grep -q '^State:.[^Z]' \"/proc/$old/status\" 2>/dev/null; do sleep 0.05; done\n\
                 fi\n\
                 '{keepster}' daemon </dev/null >/dev/null 2>&1 &\n\
                 echo $! > '{pid}' ;;\n\
                 esac\n\
                 exit 0\n",
                records = records.display(),
                calls = calls.display(),
                pid = pid.display(),
                limited = limited.display(),
                limit = if start_limit {
                    format!(": > '{}'", limited.display())
                } else {
                    ":".to_owned()
                },
                keepster = installation.program.keepster.display(),
            ),
        );

        Self {
            calls,
            pid,
            records,
        }
    }

    /// Start the unit's daemon as it runs before the Update, and wait until it answers.
    async fn daemon(&self, sandbox: &Sandbox, installation: &Installation) -> Child {
        let child = installation
            .program
            .command(sandbox, &["daemon"])
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the daemon starts");
        let pid = child.id().expect("running");
        std::fs::write(&self.pid, pid.to_string()).expect("its pid");
        let client = sandbox.client();
        eventually("the daemon to answer", || async {
            client.get("/v1/version").await.ok().map(drop)
        })
        .await;

        child
    }

    /// What it was asked, in order.
    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(&self.calls)
            .unwrap_or_default()
            .lines()
            .map(ToOwned::to_owned)
            .collect()
    }
}

impl Drop for Systemctl {
    /// Kill the daemon it started last, which is no child of the test's.
    fn drop(&mut self) {
        let pid = std::fs::read_to_string(&self.pid)
            .ok()
            .and_then(|pid| pid.trim().parse().ok())
            .and_then(Pid::new);
        drop(pid.map(Detached));
    }
}

/// A release's `keepster` that, run as the daemon, says so in the file `up` and goes on running. Run as
/// anything else, as to see whether it can be run at all, it does nothing.
fn coming_up(up: &Path) -> String {
    let up = up.display();
    format!("#!/bin/sh\n[ \"$1\" = daemon ] || exit 0\necho up > '{up}'\nexec sleep 60\n")
}

/// Once the file `up` is there, answer on the control path of `sandbox` as a daemon of `version`: what a
/// daemon run from the script of [`coming_up`] cannot do itself.
fn answer_for_it(sandbox: &Sandbox, up: PathBuf, version: &str) {
    let path = sandbox.control_path();
    let info = VersionInfo {
        build_version: version.to_owned(),
        build_hash: "unknown".to_owned(),
        api_version: "v1".to_owned(),
        store_format: None,
    };
    let router = Router::new().route(
        "/v1/version",
        get(move || std::future::ready(axum::Json(info.clone()))),
    );
    tokio::spawn(async move {
        eventually("the new daemon to be started", || async {
            up.exists().then_some(())
        })
        .await;
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("the runtime directory");
        // The previous daemon's, if it is left.
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("the control path");
        axum::serve(listener, router).await
    });
}

/// The version the daemon of `sandbox` answers with.
async fn answering(sandbox: &Sandbox) -> String {
    let version = json(&sandbox.client(), "/v1/version").await;

    version["build_version"]
        .as_str()
        .expect("a version")
        .to_owned()
}

#[tokio::test]
async fn a_daemon_that_answers_as_the_new_release_confirms_the_update() {
    let sandbox = Sandbox::new();
    let mine = b"# mine\n[files]\nexclude = [\"*.log\"]\n";
    sandbox.write_config(mine);
    let installation = Installation::new(&sandbox);
    let systemctl = Systemctl::new(&sandbox, &installation, false);
    let mut previous = systemctl.daemon(&sandbox, &installation).await;
    let up = sandbox.scratch("records").join("up");
    let keepster = coming_up(&up);
    answer_for_it(&sandbox, up, "99.0.0");
    let binaries = [("keepster", keepster.as_str()), NEW[1]];
    let releases = release(&sandbox, "99.0.0", &binaries);

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert_eq!(
        text(&run.stdout),
        format!(
            "updated Keepster from {INSTALLED} to 99.0.0\n\
             the daemon was restarted, and is running 99.0.0\n\
             no tray is running or starts at login, so none was started\n"
        )
    );
    let ended = previous.try_wait().expect("its status");
    assert!(ended.is_some(), "the previous daemon was ended");
    assert_eq!(
        systemctl.calls(),
        [
            "--user reset-failed keepster.service",
            "--user restart keepster.service"
        ]
    );
    assert_new(&installation.contents(), &binaries);
    let config = std::fs::read(sandbox.config_path()).expect("the configuration");
    assert_eq!(config, mine);
}

#[tokio::test]
async fn an_installation_without_a_tray_gains_neither_an_entry_nor_a_tray() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let _systemctl = Systemctl::new(&sandbox, &installation, false);
    let up = sandbox.scratch("records").join("up");
    let keepster = coming_up(&up);
    answer_for_it(&sandbox, up, "99.0.0");
    let releases = release(&sandbox, "99.0.0", &[("keepster", &keepster), NEW[1]]);

    let run = installation.update(&sandbox, &releases).await;

    assert_eq!(run.status.code(), Some(0), "{}", text(&run.stderr));
    assert!(!sandbox.tray_entry().exists(), "no entry");
    assert_eq!(pid_lock_holder(&tray_lock(&sandbox)), PidLockHolder::Free);
    assert_eq!(started(&sandbox), [], "no tray");
}

#[tokio::test]
async fn a_new_daemon_that_never_comes_up_leaves_the_previous_one_running_and_the_tray_alone() {
    let sandbox = Sandbox::new();
    let installation = Installation::new(&sandbox);
    let systemctl = Systemctl::new(&sandbox, &installation, true);
    let previous = systemctl.daemon(&sandbox, &installation).await;
    let (mut tray, tray_pid) = old_tray(&sandbox, false).await;
    let before = installation.contents();
    let releases = release(
        &sandbox,
        "99.0.0",
        &[("keepster", "#!/bin/sh\nexit 1\n"), NEW[1]],
    );

    let run = installation.update(&sandbox, &releases).await;

    let stderr = text(&run.stderr);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert_same_files(&installation.contents(), &before, &stderr);
    assert_eq!(
        stderr,
        "keepster: the update to 99.0.0 was undone: no daemon answered within 20s; the previous \
         binaries are back in place, and the previous daemon is running; the new daemon may have \
         started far enough that some Roots read as Unavailable (`store_too_new`) until a later update \
         succeeds\n"
    );
    assert_eq!(answering(&sandbox).await, INSTALLED);
    let lock = sandbox
        .control_path()
        .with_file_name(keepster_service::PID_FILE);
    let PidLockHolder::Held { pid: Some(now) } = pid_lock_holder(&lock) else {
        panic!("no daemon holds its lock");
    };
    assert_ne!(
        Some(now.to_string()),
        previous.id().map(|id| id.to_string())
    );
    assert!(
        tray.try_wait().expect("its status").is_none(),
        "the tray was ended"
    );
    assert_eq!(started(&sandbox), [tray_pid], "no other tray was started");
}
