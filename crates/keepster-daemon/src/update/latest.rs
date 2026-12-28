//! An Update to the latest release, the person having named none.

use std::cmp::Ordering;

use semver::Version;

use super::releases::Releases;
use super::{Failed, INSTALLED, Wanted, archive, download, sums};

/// What an installation of `installed` is to update to, no release having been named: what the latest
/// one of `releases` lists for `target`, when it is newer.
pub(super) fn wanted(
    releases: &Releases,
    installed: &Version,
    target: &str,
) -> Result<Wanted, Failed> {
    let sums = download::text(releases, "latest/download/SHA256SUMS")?;
    let latest = sums::listed(&sums, "the latest release", target, archive::SUFFIX)?;

    Ok(match latest.version.cmp_precedence(installed) {
        Ordering::Equal => Wanted::Nothing(format!("Keepster is already up to date ({INSTALLED})")),
        // Going back is made only on the person's explicit word (ADR 0015), which a plain Update
        // does not give.
        Ordering::Less => Wanted::Nothing(format!(
            "this Keepster, {INSTALLED}, is newer than the latest release, {}; nothing was changed",
            latest.version
        )),
        Ordering::Greater => Wanted::Release(latest),
    })
}
