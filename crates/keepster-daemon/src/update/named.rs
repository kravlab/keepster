//! An Update to a release the person named, rather than to the latest.

use std::cmp::Ordering;

use keepster_cli::{consent, exit};
use semver::Version;

use super::releases::Releases;
use super::sums::{self, Listed};
use super::{Failed, archive, download};

/// The version `typed` names, one leading `v` apart.
pub(super) fn version(typed: &str) -> Result<Version, Failed> {
    let number = typed.strip_prefix('v').unwrap_or(typed);
    Version::parse(number).map_err(|error| Failed {
        why: format!("{typed} is not a version: {error}"),
        unchanged: true,
        code: exit::USAGE,
    })
}

/// What an installation of `installed` is to update to, having been asked for the release `version`:
/// what `releases` lists of it for `target`, or `None` when it is what is installed. Going back to an
/// older one is warned of, and needs `consented`.
pub(super) fn wanted(
    releases: &Releases,
    version: &Version,
    installed: &Version,
    target: &str,
    consented: bool,
) -> Result<Option<Listed>, Failed> {
    let order = version.cmp_precedence(installed);
    if order == Ordering::Equal {
        return Ok(None);
    }
    // Before consent is asked for: there is nothing to consent to when there is no such release.
    let listed = listed(releases, version, target)?;
    if order == Ordering::Less {
        let warning = format!(
            "Keepster {version} is older than the installed {installed}: history written in a newer \
             store or Segment format stays unreadable to it"
        );
        if !consented {
            return Err(Failed {
                why: consent::refusal(&warning),
                unchanged: false,
                code: exit::USAGE,
            });
        }
        eprintln!("keepster: {warning}");
    }

    Ok(Some(listed))
}

/// What the release `version` of `releases` lists for `target`, read from that release's own folder.
fn listed(releases: &Releases, version: &Version, target: &str) -> Result<Listed, Failed> {
    let sums = download::text(releases, &format!("download/v{version}/SHA256SUMS")).map_err(
        |unfetched| {
            if !unfetched.missing {
                return Failed::from(unfetched);
            }
            Failed {
                why: format!("there is no release {version}: {}", unfetched.why),
                unchanged: true,
                code: exit::NOT_FOUND,
            }
        },
    )?;

    let release = format!("release {version}");
    let listed = sums::listed(&sums, &release, target, archive::SUFFIX)?;
    if listed.version.cmp_precedence(version) != Ordering::Equal {
        return Err(Failed::from(format!(
            "release {version} lists an archive of version {}: {}",
            listed.version, listed.archive
        )));
    }

    Ok(listed)
}
