//! `keepster update`: bring the binaries beside the running `keepster` to the latest release (ADR 0015).
//!
//! Part of the binary rather than of `keepster-cli`, which stays a thin client over the API: an Update
//! reaches the network and writes beside the running program, which no daemon or client does.

use std::cmp::Ordering;
use std::env::consts::{ARCH, OS};
use std::ffi::OsString;
use std::path::Path;
use std::pin::pin;
use std::sync::Arc;

use keepster_cli::{UpdateArgs, exit};
use semver::Version;

use self::installation::Installation;
use self::interrupt::{Attempt, INTERRUPTED};
use self::releases::{Releases, Unfetched};
use crate::StopSignals;

mod archive;
mod download;
mod installation;
mod interrupt;
mod named;
mod releases;
mod replace;
mod sums;
mod target;
#[cfg(test)]
mod tests;

/// This build's version, which is what is installed beside it.
const INSTALLED: &str = env!("CARGO_PKG_VERSION");

/// Run `keepster update` as `asked`, and return the exit code: what it did goes to standard output,
/// why it could not to standard error.
pub(crate) async fn update(asked: &UpdateArgs) -> u8 {
    let unheard = |error| format!("could not wait for a stop signal: {error}");
    let stop = match StopSignals::listen() {
        Ok(stop) => stop,
        Err(error) => {
            eprintln!("{}", complaint(&Failed::from(unheard(error))));
            return exit::OTHER;
        }
    };
    let attempt = Arc::new(Attempt::default());
    let mut working = pin!(work(Arc::clone(&attempt), asked.clone()));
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
        Ok(said) => {
            println!("{said}");
            exit::SUCCESS
        }
        Err(failed) => {
            eprintln!("{}", complaint(&failed));
            failed.code
        }
    }
}

/// Do the Update `attempt` is, of the installation of this program and from the releases the environment
/// names, and return what to tell the person.
async fn work(attempt: Arc<Attempt>, asked: UpdateArgs) -> Result<String, Failed> {
    // Blocking from end to end, so it keeps off the runtime's own threads.
    tokio::task::spawn_blocking(move || {
        let exe = std::env::current_exe()
            .map_err(|error| format!("this program's own path could not be read: {error}"))?;
        run(
            &attempt,
            &exe,
            std::env::var_os("KEEPSTER_RELEASES_URL"),
            OS,
            ARCH,
            &asked,
        )
    })
    .await
    .unwrap_or_else(|error| {
        // What a task that panicked had done by then is not known.
        Err(Failed {
            why: format!("the update stopped unexpectedly: {error}"),
            unchanged: false,
            code: exit::OTHER,
        })
    })
}

/// What a person is told of an Update that stopped.
fn complaint(failed: &Failed) -> String {
    let kept = if failed.unchanged {
        "; nothing was changed"
    } else {
        ""
    };

    format!("keepster: {}{kept}", failed.why)
}

/// Update the installation of `exe` from the releases `setting` names, for the platform `os` and
/// `arch`, to the release `asked` names or else the latest, and return what to tell the person. It
/// goes no further than it had come once `attempt` is interrupted.
fn run(
    attempt: &Attempt,
    exe: &Path,
    setting: Option<OsString>,
    os: &str,
    arch: &str,
    asked: &UpdateArgs,
) -> Result<String, Failed> {
    // Before anything is looked at: what was typed is wrong wherever it was typed.
    let named = asked.version.as_deref().map(named::version).transpose()?;
    let target = target::release_target(os, arch)?;
    let installation = Installation::of(exe)?;
    // Before anything is fetched: a download that could not be installed is for nothing.
    attempt.uninterrupted(|| installation.check_writable())?;
    let releases = Releases::from_setting(setting)?;
    let installed = Version::parse(INSTALLED)
        .map_err(|error| format!("this build's version {INSTALLED} is not one: {error}"))?;
    let wanted = match named {
        Some(version) => match named::wanted(&releases, &version, &installed, target, asked.yes)? {
            Some(listed) => listed,
            None => {
                return Ok(format!(
                    "Keepster {version} is already installed; nothing was changed"
                ));
            }
        },
        None => {
            let sums = download::text(&releases, "latest/download/SHA256SUMS")?;
            let latest = sums::listed(&sums, "the latest release", target, archive::SUFFIX)?;
            match latest.version.cmp_precedence(&installed) {
                Ordering::Equal => {
                    return Ok(format!("Keepster is already up to date ({INSTALLED})"));
                }
                // Going back is made only on the person's explicit word (ADR 0015), which a plain
                // Update does not give.
                Ordering::Less => {
                    return Ok(format!(
                        "this Keepster, {INSTALLED}, is newer than the latest release, {}; nothing was changed",
                        latest.version
                    ));
                }
                Ordering::Greater => latest,
            }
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
    replace::replace(
        &installation.replacements(&temporary),
        &format!("{suffix:016x}"),
        cfg!(windows),
        &mut |original, link| std::fs::hard_link(original, link),
        &mut |from, to| std::fs::rename(from, to),
    )?;

    Ok(format!(
        "updated Keepster from {INSTALLED} to {}\nnothing was started or restarted; a daemon or a \
         tray already running goes on as before",
        wanted.version
    ))
}

/// Why an Update stopped.
#[derive(Debug)]
struct Failed {
    /// What went wrong.
    why: String,
    /// Whether what a person is told is to end by saying that nothing was changed: not when the
    /// installation directory is no longer as it was, nor when `why` says so itself.
    unchanged: bool,
    /// The exit code the command ends with.
    code: u8,
}

/// What fails before the installation is touched leaves it as it was.
impl From<String> for Failed {
    fn from(why: String) -> Self {
        Self {
            why,
            unchanged: true,
            code: exit::OTHER,
        }
    }
}

/// A file that could not be fetched leaves the installation as it was, whether it is missing or not.
impl From<Unfetched> for Failed {
    fn from(unfetched: Unfetched) -> Self {
        Self::from(unfetched.why)
    }
}
