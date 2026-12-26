//! `keepster update`: bring the binaries beside the running `keepster` to the latest release, or to
//! the one `--version` names, and have what is running run it (ADR 0015).
//!
//! Part of the binary rather than of `keepster-cli`, which stays a thin client over the API: an Update
//! reaches the network and writes beside the running program, which no daemon or client does.

use std::cmp::Ordering;
use std::env::consts::{ARCH, OS};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;

use keepster_cli::{UpdateArgs, exit};
use keepster_service::autostart;
use semver::Version;

pub(crate) use self::installation::clear_moved_aside;

use self::installation::Installation;
use self::interrupt::{Attempt, INTERRUPTED};
use self::releases::{Releases, Unfetched};
use self::replace::Replaced;
use self::restart::{Daemon, Done};
use self::sums::Listed;
use crate::StopSignals;

mod archive;
mod download;
mod installation;
mod interrupt;
mod latest;
mod named;
mod releases;
mod replace;
mod restart;
mod sums;
mod target;
#[cfg(test)]
mod tests;

/// This build's version, which is what is installed beside it.
const INSTALLED: &str = env!("CARGO_PKG_VERSION");

/// Run `keepster update` as `asked`, and return the exit code: what it did goes to standard output,
/// why it could not to standard error. The daemon to restart is confirmed on `control_path`, which is
/// `None` where the platform has no place for one.
pub(crate) async fn update(asked: &UpdateArgs, control_path: Option<&Path>) -> u8 {
    let unheard = |error| format!("could not wait for a stop signal: {error}");
    let stop = match StopSignals::listen() {
        Ok(stop) => stop,
        Err(error) => {
            eprintln!("{}", complaint(&Failed::from(unheard(error))));
            return exit::OTHER;
        }
    };
    let attempt = Arc::new(Attempt::default());
    let mut working = pin!(work(
        Arc::clone(&attempt),
        asked.clone(),
        control_path.map(Path::to_path_buf),
    ));
    let outcome = tokio::select! {
        // In this order: the wait takes the signals over when it is first asked, and the work begins
        // when it is, so there is no moment of the work a signal ends the process in.
        biased;
        stopped = stop.requested() => {
            let (why, code) = match stopped {
                Ok(signal) => (INTERRUPTED.to_owned(), signal.exit_code()),
                Err(error) => (unheard(error), exit::OTHER),
            };
            if attempt.interrupt() {
                eprintln!("{}", complaint(&Failed::from(why)));
                // Not by returning, as the runtime would then wait for the work, which may be blocked
                // in a read for minutes.
                std::process::exit(code.into());
            }
            working.await
        }
        outcome = &mut working => outcome,
    };

    match outcome {
        Ok(done) => {
            println!("{}", done.said);
            let Some(not_done) = done.not_done else {
                return exit::SUCCESS;
            };
            // The Update stands; the exit code says that something of it was not done.
            eprintln!("keepster: {not_done}");
            exit::OTHER
        }
        Err(failed) => {
            eprintln!("{}", complaint(&failed));
            failed.code
        }
    }
}

/// Do the Update `attempt` is, of the installation of this program and from the releases the environment
/// names, with the daemon answering on `control_path`, and return what to tell the person.
async fn work(
    attempt: Arc<Attempt>,
    asked: UpdateArgs,
    control_path: Option<PathBuf>,
) -> Result<Done, Failed> {
    // Blocking from end to end, so it keeps off the runtime's own threads.
    let outcome = tokio::task::spawn_blocking(move || {
        let exe = std::env::current_exe()
            .map_err(|error| format!("this program's own path could not be read: {error}"))?;
        run(
            &attempt,
            &exe,
            std::env::var_os("KEEPSTER_RELEASES_URL"),
            OS,
            ARCH,
            &asked,
            Daemon::of(autostart::autostart(), control_path),
        )
    })
    .await
    .unwrap_or_else(|error| {
        // What a task that panicked had done by then is not known.
        Err(Failed {
            why: format!("the update stopped unexpectedly: {error}"),
            say_unchanged: false,
            code: exit::OTHER,
        })
    })?;

    match outcome {
        Outcome::Nothing(said) => Ok(Done {
            said,
            not_done: None,
        }),
        Outcome::Swapped(swapped) => restart::finish(swapped).await,
    }
}

/// What a person is told of an Update that stopped.
fn complaint(failed: &Failed) -> String {
    let kept = if failed.say_unchanged {
        "; nothing was changed"
    } else {
        ""
    };

    format!("keepster: {}{kept}", failed.why)
}

/// Put the release `asked` names, or else the latest, of the releases `setting` names for the platform
/// `os` and `arch` in place of the installation of `exe`, and return what was done, with nothing
/// restarted yet. `daemon` is what is then to be done with the daemon, or why that is not possible. It
/// goes no further than it had come once `attempt` is interrupted.
fn run(
    attempt: &Attempt,
    exe: &Path,
    setting: Option<OsString>,
    os: &str,
    arch: &str,
    asked: &UpdateArgs,
    daemon: Result<Daemon, String>,
) -> Result<Outcome, Failed> {
    // Before anything is looked at: what was typed is wrong wherever it was typed.
    let named = asked.version.as_deref().map(named::version).transpose()?;
    // Before anything is fetched: an Update that could not be confirmed is not begun.
    let daemon = daemon?;
    let target = target::release_target(os, arch)?;
    let installation = Installation::of(exe)?;
    // Before anything is fetched: a download that could not be installed is for nothing.
    attempt.uninterrupted(|| installation.check_writable())?;
    let releases = Releases::from_setting(setting)?;
    let installed = Version::parse(INSTALLED)
        .map_err(|error| format!("this build's version {INSTALLED} is not one: {error}"))?;
    let found = match named {
        Some(version) => named::wanted(&releases, &version, &installed, target, asked.yes)?,
        None => latest::wanted(&releases, &installed, target)?,
    };
    let wanted = match found {
        Wanted::Release(listed) => listed,
        Wanted::Nothing(said) => {
            // What an earlier Update could not remove, such as a file then running on Windows.
            clear_moved_aside(exe);
            return Ok(Outcome::Nothing(said));
        }
    };

    // Fetched from that version's own release, never from `latest/`, so that a release published in
    // between cannot mix into this Update.
    let temporary = attempt.temporary_directory()?;
    let saved = temporary.join(&wanted.archive);
    let file = format!("download/v{}/{}", wanted.version, wanted.archive);
    download::checked(&releases, &file, &wanted.sha256, &saved)?;
    let folder = format!("keepster-{}-{target}", wanted.version);
    archive::extract(&saved, &folder, &installation::binaries(), &temporary)
        .map_err(|why| format!("could not unpack {}: {why}", wanted.archive))?;

    // Not the clock's (ADR 0012): the old files kept aside only need names of their own.
    let suffix =
        getrandom::u64().map_err(|error| format!("no random name could be made: {error}"))?;
    attempt.begin_replacing()?;
    let files = replace::replace(
        &installation.replacements(&temporary),
        &format!("{suffix:016x}"),
        cfg!(windows),
        &mut |original, link| std::fs::hard_link(original, link),
        &mut |from, to| std::fs::rename(from, to),
    )?;

    let [tray, _] = installation::binaries();
    Ok(Outcome::Swapped(Swapped {
        newer: wanted.version.cmp_precedence(&installed) == Ordering::Greater,
        version: wanted.version,
        exe: exe.to_owned(),
        tray: installation.directory().join(tray),
        files,
        daemon,
    }))
}

/// What an Update did to the installation.
#[derive(Debug)]
enum Outcome {
    /// Nothing, there being nothing to do: what to tell the person.
    Nothing(String),
    /// The release's binaries are in place, and what is running is still the previous release.
    Swapped(Swapped),
}

/// A release put in place, which can still be undone.
#[derive(Debug)]
struct Swapped {
    /// The release's version.
    version: Version,
    /// Whether it is newer than the one it replaced.
    newer: bool,
    /// The path `keepster` was run as, which the running program can no longer be asked for: its own
    /// file was moved aside or replaced.
    exe: PathBuf,
    /// Where the tray of this installation is, or would be.
    tray: PathBuf,
    /// The files replaced, and where the previous ones are kept.
    files: Replaced,
    /// What is to be done with the daemon.
    daemon: Daemon,
}

impl Swapped {
    /// What a person is told of the release put in place.
    fn said(&self) -> String {
        format!("updated Keepster from {INSTALLED} to {}", self.version)
    }
}

/// What an Update is to do, as the releases have it.
enum Wanted {
    /// Install this release.
    Release(Listed),
    /// Nothing, there being nothing to do: what to tell the person.
    Nothing(String),
}

/// Why an Update stopped.
#[derive(Debug)]
struct Failed {
    /// What went wrong.
    why: String,
    /// Whether what a person is told is to end by saying that nothing was changed: not when the
    /// installation directory is no longer as it was, nor when `why` says so itself.
    say_unchanged: bool,
    /// The exit code the command ends with.
    code: u8,
}

impl Failed {
    /// A failure for the reason `why` that left the installation as it was, ending the command with
    /// `code`.
    fn with_code(why: String, code: u8) -> Self {
        Self {
            why,
            say_unchanged: true,
            code,
        }
    }
}

/// What fails before the installation is touched leaves it as it was.
impl From<String> for Failed {
    fn from(why: String) -> Self {
        Self::with_code(why, exit::OTHER)
    }
}

/// A file that could not be fetched leaves the installation as it was, whether it is missing or not.
impl From<Unfetched> for Failed {
    fn from(unfetched: Unfetched) -> Self {
        Self::from(unfetched.why)
    }
}
