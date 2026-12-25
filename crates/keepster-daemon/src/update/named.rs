//! An Update to a release the person named, rather than to the latest.

use std::cmp::Ordering;

use keepster_cli::{consent, exit};
use semver::Version;

use super::releases::Releases;
use super::sums::{self, Listed};
use super::{Failed, Wanted, archive, download};

/// The version `typed` names, one leading `v` apart.
pub(super) fn version(typed: &str) -> Result<Version, Failed> {
    let number = typed.strip_prefix('v').unwrap_or(typed);
    Version::parse(number).map_err(|error| {
        Failed::with_code(format!("{typed} is not a version: {error}"), exit::USAGE)
    })
}

/// What an installation of `installed` is to update to, having been asked for the release `version`:
/// what `releases` lists of it for `target`, or nothing when it is what is installed, build metadata
/// included. Going back to an older one is warned of, and needs `consented`.
pub(super) fn wanted(
    releases: &Releases,
    version: &Version,
    installed: &Version,
    target: &str,
    consented: bool,
) -> Result<Wanted, Failed> {
    if version == installed {
        return Ok(Wanted::Nothing(format!(
            "Keepster {version} is already installed; nothing was changed"
        )));
    }
    // Before consent is asked for: there is nothing to consent to when there is no such release.
    let listed = listed(releases, version, target)?;
    // One with the installed version's precedence is neither older nor newer.
    if version.cmp_precedence(installed) == Ordering::Less {
        let warning = format!(
            "Keepster {version} is older than the installed {installed}: history written in a newer \
             store or Segment format stays unreadable to it"
        );
        if !consented {
            return Err(Failed {
                why: consent::refusal(&warning),
                say_unchanged: false,
                code: exit::USAGE,
            });
        }
        eprintln!("keepster: {warning}");
    }

    Ok(Wanted::Release(listed))
}

/// What the release `version` of `releases` lists for `target`, read from that release's own folder.
fn listed(releases: &Releases, version: &Version, target: &str) -> Result<Listed, Failed> {
    let sums = download::text(releases, &format!("download/v{version}/SHA256SUMS")).map_err(
        |unfetched| {
            if !unfetched.missing {
                return Failed::from(unfetched);
            }
            let why = format!("there is no release {version}: {}", unfetched.why);
            Failed::with_code(why, exit::NOT_FOUND)
        },
    )?;

    let release = format!("release {version}");
    let listed = sums::listed(&sums, &release, target, archive::SUFFIX)?;
    if listed.version != *version {
        return Err(Failed::from(format!(
            "release {version} lists an archive of version {}: {}",
            listed.version, listed.archive
        )));
    }

    Ok(listed)
}
