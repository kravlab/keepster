//! `keepster update`: bring the binaries beside the running `keepster` to the latest release (ADR 0015).
//!
//! Part of the binary rather than of `keepster-cli`, which stays a thin client over the API: an Update
//! reaches the network and writes beside the running program, which no daemon or client does.

use std::cmp::Ordering;
use std::env::consts::{ARCH, EXE_SUFFIX, OS};
use std::ffi::OsString;
use std::path::Path;

use keepster_cli::exit;
use semver::Version;

use self::installation::Installation;
use self::releases::Releases;

mod archive;
mod download;
mod installation;
mod releases;
mod replace;
mod sums;
mod target;
#[cfg(test)]
mod tests;

/// This build's version, which is what is installed beside it.
const INSTALLED: &str = env!("CARGO_PKG_VERSION");

/// Run `keepster update`, and return the exit code: what it did goes to standard output, why it
/// could not to standard error.
pub(crate) async fn update() -> u8 {
    // Blocking from end to end, so it keeps off the runtime's own threads.
    let outcome = tokio::task::spawn_blocking(|| {
        let exe = std::env::current_exe()
            .map_err(|error| format!("this program's own path could not be read: {error}"))?;
        run(&exe, std::env::var_os("KEEPSTER_RELEASES_URL"), OS, ARCH)
    })
    .await
    .unwrap_or_else(|error| {
        // What a task that panicked had done by then is not known.
        Err(Failed {
            why: format!("the update stopped unexpectedly: {error}"),
            unchanged: false,
        })
    });

    match outcome {
        Ok(said) => {
            println!("{said}");
            exit::SUCCESS
        }
        Err(failed) => {
            eprintln!("{}", complaint(&failed));
            exit::OTHER
        }
    }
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
/// `arch`, and return what to tell the person.
fn run(exe: &Path, setting: Option<OsString>, os: &str, arch: &str) -> Result<String, Failed> {
    let target = target::release_target(os, arch)?;
    let installation = Installation::of(exe)?;
    // Before anything is fetched: a download that could not be installed is for nothing.
    installation.check_writable()?;
    let releases = Releases::from_setting(setting)?;
    let sums = download::text(&releases, "latest/download/SHA256SUMS")?;
    let latest = sums::listed(&sums, target, archive::SUFFIX)?;
    let installed = Version::parse(INSTALLED)
        .map_err(|error| format!("this build's version {INSTALLED} is not one: {error}"))?;
    match latest.version.cmp_precedence(&installed) {
        Ordering::Equal => return Ok(format!("Keepster is already up to date ({INSTALLED})")),
        // Going back is made only on the person's explicit word (ADR 0015), which is not given here.
        Ordering::Less => {
            return Ok(format!(
                "this Keepster, {INSTALLED}, is newer than the latest release, {}; nothing was changed",
                latest.version
            ));
        }
        Ordering::Greater => {}
    }

    // Fetched from that version's own release, never from `latest/`, so that a release published in
    // between cannot mix into this Update.
    let temporary = tempfile::tempdir()
        .map_err(|error| format!("no temporary directory could be made: {error}"))?;
    let saved = temporary.path().join(&latest.archive);
    let file = format!("download/v{}/{}", latest.version, latest.archive);
    download::checked(&releases, &file, &latest.sha256, &saved)?;
    let folder = format!("keepster-{}-{target}", latest.version);
    let names = ["keepster", "keepster-tray"].map(|name| format!("{name}{EXE_SUFFIX}"));
    archive::extract(&saved, &folder, &names, temporary.path())
        .map_err(|why| format!("could not unpack {}: {why}", latest.archive))?;

    // Not the clock's (ADR 0012): the files moved aside only need names of their own.
    let suffix =
        getrandom::u64().map_err(|error| format!("no random name could be made: {error}"))?;
    replace::replace(
        &installation.replacements(temporary.path()),
        &format!("{suffix:016x}"),
        &mut |from, to| std::fs::rename(from, to),
    )?;

    Ok(format!(
        "updated Keepster from {INSTALLED} to {}\nnothing was started or restarted; a daemon or a \
         tray already running goes on as before",
        latest.version
    ))
}

/// Why an Update stopped.
#[derive(Debug)]
struct Failed {
    /// What went wrong.
    why: String,
    /// Whether the installation directory is as it was.
    unchanged: bool,
}

/// What fails before the installation is touched leaves it as it was.
impl From<String> for Failed {
    fn from(why: String) -> Self {
        Self {
            why,
            unchanged: true,
        }
    }
}
