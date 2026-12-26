//! What follows the replacing: the daemon restarted from the new binaries and seen to answer as the new
//! release, or the previous binaries put back and the previous daemon restarted from them; then the tray.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use keepster_api::VersionInfo;
use keepster_cli::{DaemonClient, exit};
use keepster_service::autostart::{self, Autostart, ServiceError};

use super::{Failed, INSTALLED, Swapped, clear_moved_aside};
use crate::supervised::tray::{Said, tray_updated};
use crate::supervised::{START_PATIENCE, blocking};

#[cfg(test)]
mod tests;

/// How often a daemon is asked for its version while one is waited for.
const POLL: Duration = Duration::from_millis(100);

/// How long a daemon that nothing was able to restart has to say that it is still there.
const GLANCE: Duration = Duration::from_secs(1);

/// What an Update has to do with this installation's daemon.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Daemon {
    /// Its autostart is installed: it is restarted, and has to answer on this control path.
    Supervised(PathBuf),
    /// It is neither started nor restarted.
    Unsupervised {
        /// Why not, for a person.
        why: String,
        /// Where one started by hand would answer, where the platform has such a place.
        control_path: Option<PathBuf>,
    },
}

impl Daemon {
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

/// What a person is told of an Update that stands.
pub(super) struct Done {
    /// What was done, for standard output.
    pub(super) said: String,
    /// What was not done as asked, for standard error and the exit code.
    pub(super) not_done: Option<String>,
}

/// Have what is running run the release `swapped` put in place, the daemon first and then the tray, and
/// remove the previous files; or undo the Update when that daemon is not confirmed. The tray is not
/// touched before the daemon is confirmed, so an Update that is undone has left it alone.
pub(super) async fn finish(swapped: Swapped) -> Result<Done, Failed> {
    let to = swapped.version.to_string();
    let daemon_said = match &swapped.daemon {
        Daemon::Supervised(control_path) => {
            let started = blocking(autostart::restart).await;
            let confirmed = match &started {
                Ok(()) => answering(control_path, |version| version == to, START_PATIENCE).await,
                Err(error) => Err(refused(error)),
            };
            if let Err(why) = confirmed {
                return Err(undo(&swapped, control_path, &why, started.is_ok()).await);
            }
            format!("the daemon was restarted, and is running {to}")
        }
        Daemon::Unsupervised { why, control_path } => {
            let answers = control_path
                .as_deref()
                .is_some_and(keepster_service::daemon_answers);
            left_alone(why, answers)
        }
    };

    let mut said = format!("{}\n{daemon_said}", swapped.said());
    let tray = swapped.tray.clone();
    let mut not_done = None;
    match tray_updated(&blocking(move || autostart::tray::restart(&tray)).await) {
        Said::Done(tray) => said.push_str(&format!("\n{tray}")),
        Said::NotDone(tray) => not_done = Some(tray),
    }
    // Last, as on Windows the previous tray's file goes only once that tray has ended.
    clear_moved_aside(&swapped.exe);

    Ok(Done { said, not_done })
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

/// Put back what `swapped` replaced and restart the previous daemon, the new one not having been
/// confirmed on `control_path` because of `why`. `started` says whether the service manager had accepted
/// to start the new one.
async fn undo(swapped: &Swapped, control_path: &Path, why: &str, started: bool) -> Failed {
    let to = swapped.version.to_string();
    let put_back = swapped
        .files
        .put_back(&mut |from, to| std::fs::rename(from, to));
    let whole = put_back.is_ok();
    // With a file not put back, which release comes up is not known, and any is better than none.
    let daemon = match blocking(autostart::restart).await {
        Ok(()) => {
            let expected = |version: &str| !whole || version == INSTALLED;
            answering(control_path, expected, START_PATIENCE).await
        }
        // The one running before may never have been stopped.
        Err(error) => answering(control_path, |version| !whole || version != to, GLANCE)
            .await
            .map_err(|_| refused(&error)),
    };

    Failed {
        why: undone(&to, why, &put_back, &daemon, started && swapped.newer),
        say_unchanged: false,
        code: exit::OTHER,
    }
}

/// What a person is told of the Update to `to` that was not confirmed because of `why`: whether the
/// previous binaries were `put_back`, and which release's `daemon` answers after that or why none does.
/// `rewritten` says that a newer daemon may have come up far enough to rewrite Registry records (ADR 0010).
fn undone(
    to: &str,
    why: &str,
    put_back: &Result<(), String>,
    daemon: &Result<String, String>,
    rewritten: bool,
) -> String {
    // Why no daemon answers, told once when it is what kept the new one from being confirmed too.
    let because = |silent: &str| {
        if silent == why {
            ", for the same reason".to_owned()
        } else {
            format!(": {silent}")
        }
    };
    let mut told = match (put_back, daemon) {
        (Ok(()), Ok(_)) => format!(
            "the update to {to} was undone: {why}; the previous binaries are back in place, and the \
             previous daemon is running"
        ),
        (Ok(()), Err(silent)) => format!(
            "the update to {to} was undone: {why}; the previous binaries are back in place, but the \
             previous daemon is not running{}",
            because(silent)
        ),
        (Err(kept), Ok(version)) => format!(
            "the update to {to} failed and could not be undone: {why}; {kept}; the daemon running now \
             is {version}"
        ),
        (Err(kept), Err(silent)) => format!(
            "the update to {to} failed and could not be undone: {why}; {kept}; no daemon is running{}",
            because(silent)
        ),
    };
    if rewritten {
        told.push_str(
            "; the new daemon may have started far enough that some Roots read as Unavailable \
             (`store_too_new`) until a later update succeeds",
        );
    }

    told
}

/// Why the service manager's `error` left no daemon restarted, for a person.
fn refused(error: &ServiceError) -> String {
    format!("the service manager did not restart the daemon: {error}")
}

/// Wait up to `patience` for a daemon whose version is `expected` to answer on `control_path`, and return
/// that version, or why there was none. One that answers as another version is asked again, as the
/// previous daemon may still be there for a moment.
async fn answering(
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
