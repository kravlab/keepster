//! What follows the replacing: the daemon restarted from the new binaries and seen to answer as the new
//! release, or the Update [undone](super::undo); then the tray.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use keepster_api::VersionInfo;
use keepster_cli::DaemonClient;
use keepster_service::autostart::{self, Autostart};

use super::undo::undo;
use super::{Failed, Swapped};
use crate::service_manager::{START_PATIENCE, blocking};
use crate::tray_report::{Said, tray_updated};

#[cfg(test)]
mod tests;

/// How often a daemon is asked for its version while one is waited for.
const POLL: Duration = Duration::from_millis(100);

/// What an Update has to do with this installation's daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Daemon {
    /// Its autostart is installed: it is restarted, and has to answer on this control path.
    Supervised(PathBuf),
    /// The daemon's autostart runs another `keepster` than the one updated, the program at this path:
    /// that daemon is another installation's, and is neither started nor restarted.
    Another(PathBuf),
    /// It is neither started nor restarted.
    Unsupervised {
        /// Why not, for a person.
        why: String,
        /// Where one started by hand would answer, where the platform has such a place.
        control_path: Option<PathBuf>,
    },
}

impl Daemon {
    /// What an Update of the installation run as `exe` has to do with the daemon, by the platform's
    /// autostart as it is now and with `control_path` to ask on. Asked before anything is replaced:
    /// afterwards the running program's own path no longer resolves on Linux.
    pub(super) fn found(exe: &Path, control_path: Option<PathBuf>) -> Result<Self, String> {
        match autostart::installed_program().filter(|program| runs_another(program, exe)) {
            // Nothing is waited for, so no control path is needed.
            Some(program) => Ok(Self::Another(program)),
            None => Self::of(autostart::autostart(), control_path),
        }
    }

    /// What an Update has to do with the daemon whose autostart reads as `autostart` and which answers on
    /// `control_path`. An error for one that would be restarted and could not be heard from.
    pub(super) fn of(autostart: Autostart, control_path: Option<PathBuf>) -> Result<Self, String> {
        let why = match autostart {
            Autostart::Installed => {
                return control_path.map(Self::Supervised).ok_or_else(|| {
                    "an update restarts the daemon and waits for it to answer, and this platform has \
                     no per-user runtime directory to reach it in; pass --control-path <PATH>"
                        .to_owned()
                });
            }
            Autostart::Disabled => "the daemon's autostart is disabled".to_owned(),
            Autostart::NotInstalled => "the daemon's autostart is not installed".to_owned(),
            Autostart::Unknown(why) => {
                format!("whether the daemon's autostart is installed is unknown ({why})")
            }
        };

        Ok(Self::Unsupervised { why, control_path })
    }
}

/// Whether `program` is another file than `exe`, links followed on both sides, as a package manager's link
/// may be what a unit names. A program that is not there any more is not `exe`.
fn runs_another(program: &Path, exe: &Path) -> bool {
    program.canonicalize().ok() != exe.canonicalize().ok()
}

/// Why the daemon is not this installation's, `program` being what its autostart runs, for a person.
pub(super) fn another_installations(program: &Path) -> String {
    autostart_runs_another("daemon", program)
}

/// Why `part` of Keepster is not this installation's, `program` being what its autostart runs, for a
/// person.
fn autostart_runs_another(part: &str, program: &Path) -> String {
    format!(
        "the {part}'s autostart runs another Keepster, {}",
        program.display()
    )
}

/// What an Update does with the tray of the installation whose tray is at `tray`, and what a person is told
/// of it. One whose autostart runs another tray is another installation's: no tray is ended or started,
/// whichever holds the tray's lock. Where the program cannot be told, or there is no autostart entry, the
/// tray is taken for this installation's.
fn tray_replaced(tray: &Path) -> Said {
    match autostart::tray::installed_program().filter(|program| runs_another(program, tray)) {
        Some(program) => Said::Done(format!(
            "{}, so no tray was ended or started",
            autostart_runs_another("tray", &program)
        )),
        None => tray_updated(&autostart::tray::restart(tray)),
    }
}

/// What a person is told of an Update that stands.
pub(super) struct Standing {
    /// What was done, for standard output.
    pub(super) said: String,
    /// Each thing that was not done as asked, for standard error and the exit code.
    pub(super) not_done: Vec<String>,
}

/// Have what is running run the release `swapped` put in place, the daemon first and then the tray, and
/// remove the previous files and the marker; or undo the Update when that daemon is not confirmed. The tray
/// is not touched before the daemon is confirmed, so an Update that is undone has left it alone. What a
/// person is told of one that stands begins with `done`.
pub(super) async fn finish(swapped: Swapped, done: &str) -> Result<Standing, Failed> {
    // As text, which is how a daemon names its version.
    let to = swapped.record.to.to_string();
    let daemon_said = match &swapped.daemon {
        Daemon::Supervised(control_path) => {
            if let Err(silent) = restarted(control_path, |version| version == to).await {
                let control_path = control_path.clone();
                return Err(undo(swapped, &control_path, &silent).await);
            }
            format!("the daemon was restarted, and is running {to}")
        }
        Daemon::Unsupervised { why, control_path } => {
            let answers = control_path
                .as_deref()
                .is_some_and(keepster_service::daemon_answers);
            left_alone(why, answers)
        }
        // Whatever answers now is not this installation's to speak of.
        Daemon::Another(program) => format!(
            "{}, so that daemon was left alone",
            another_installations(program)
        ),
    };

    let mut said = format!("{done}\n{daemon_said}");
    let tray = swapped.installation.tray();
    let mut not_done = Vec::new();
    let tray_said = blocking(move || Ok(tray_replaced(&tray)))
        .await
        // Only a step that stopped unexpectedly comes to this.
        .unwrap_or_else(|error| tray_updated(&Err(error)));
    match tray_said {
        Said::Done(tray) => said.push_str(&format!("\n{tray}")),
        Said::NotDone(tray) => not_done.push(tray),
    }
    // Last, as on Windows the previous tray's file goes only once that tray has ended.
    swapped.marker.end(&swapped.installation);

    Ok(Standing { said, not_done })
}

/// What a person is told of a daemon left alone because of `why`, `answers` saying whether one is there.
fn left_alone(why: &str, answers: bool) -> String {
    if answers {
        format!(
            "{why}, so the daemon running now was not restarted: it goes on as the previous release \
             until it is"
        )
    } else {
        format!("{why}, so no daemon was started")
    }
}

/// Why a daemon that was to be restarted is not there.
pub(super) struct Silent {
    /// For a person.
    pub(super) why: String,
    /// Whether the service manager accepted to start it, so that it may have run for a while.
    pub(super) started: bool,
}

/// Restart the daemon from the files now in place, wait for one whose version is `expected` to answer on
/// `control_path`, and return that version.
pub(super) async fn restarted(
    control_path: &Path,
    expected: impl Fn(&str) -> bool,
) -> Result<String, Silent> {
    blocking(autostart::restart).await.map_err(|error| Silent {
        why: format!("the service manager did not restart the daemon: {error}"),
        started: false,
    })?;

    answering(control_path, expected, START_PATIENCE)
        .await
        .map_err(|why| Silent { why, started: true })
}

/// Wait up to `patience` for a daemon whose version is `expected` to answer on `control_path`, and return
/// that version, or why there was none. One that answers as another version is asked again, as the
/// previous daemon may still be there for a moment.
pub(super) async fn answering(
    control_path: &Path,
    expected: impl Fn(&str) -> bool,
    patience: Duration,
) -> Result<String, String> {
    let deadline = Instant::now() + patience;
    let client = DaemonClient::new(control_path);
    let mut other = None;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        // Bounded too: what accepts a connection may never answer on it. That says nothing new about
        // which version is there, where finding nobody does.
        if let Ok(answered) = tokio::time::timeout(left, version(&client)).await {
            match answered {
                Some(version) if expected(&version) => return Ok(version),
                answered => other = answered,
            }
        }
        if Instant::now() + POLL >= deadline {
            break;
        }
        tokio::time::sleep(POLL).await;
    }

    Err(match other {
        Some(version) => format!("the daemon answering after {patience:?} was still {version}"),
        None => format!("no daemon answered within {patience:?}"),
    })
}

/// The version of the daemon `client` reaches, or `None` when none answers with one.
async fn version(client: &DaemonClient) -> Option<String> {
    let response = client.get("/v1/version").await.ok()?;

    serde_json::from_slice::<VersionInfo>(&response.body)
        .ok()
        .map(|info| info.build_version)
}
