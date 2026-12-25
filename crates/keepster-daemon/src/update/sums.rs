//! Reading a release's `SHA256SUMS`: the archive it lists for a target, and so the release's version.

use semver::Version;

/// The archive a `SHA256SUMS` lists for one target.
pub(super) struct Listed {
    /// The release's version, as the archive's name carries it.
    pub(super) version: Version,
    /// The archive's file name.
    pub(super) archive: String,
    /// Its SHA-256 in hexadecimal, in the case it is written in.
    pub(super) sha256: String,
}

/// The first archive `keepster-<version>-<target><suffix>` that `sums` lists, read as `install.sh`
/// reads it: `<hex>  <file>` lines, a `*` before a file hashed in binary mode. `release` is what a
/// person is told the release is, such as `the latest release`.
pub(super) fn listed(
    sums: &str,
    release: &str,
    target: &str,
    suffix: &str,
) -> Result<Listed, String> {
    let ending = format!("-{target}{suffix}");
    let (version, archive, sha256) = sums
        .lines()
        .find_map(|line| {
            let mut fields = line.split_whitespace();
            let sha256 = fields.next()?;
            let file = fields.next()?;
            let file = file.strip_prefix('*').unwrap_or(file);
            let version = file.strip_prefix("keepster-")?.strip_suffix(&ending)?;
            (!version.is_empty()).then_some((version, file, sha256))
        })
        .ok_or_else(|| format!("{release} has no build for {target}"))?;
    let version = Version::parse(version)
        .map_err(|error| format!("{release}'s {archive} names no version: {error}"))?;

    Ok(Listed {
        version,
        archive: archive.to_owned(),
        sha256: sha256.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: &str = "x86_64-unknown-linux-musl";
    const RELEASE: &str = "the latest release";

    #[test]
    fn the_targets_line_names_the_version_the_archive_and_its_checksum() {
        let sums = "\
            aaaa  keepster-1.2.3-aarch64-apple-darwin.tar.xz\n\
            bbbb  other-1.2.3-x86_64-unknown-linux-musl.tar.xz\n\
            cccc  keepster--x86_64-unknown-linux-musl.tar.xz\n\
            \n\
            dddd\n\
            ABCD  keepster-1.2.3-rc.1-x86_64-unknown-linux-musl.tar.xz\n\
            ffff  keepster-9.9.9-x86_64-unknown-linux-musl.tar.xz\n";

        let listed = listed(sums, RELEASE, TARGET, ".tar.xz").expect("listed");

        assert_eq!(listed.version.to_string(), "1.2.3-rc.1");
        assert_eq!(
            listed.archive,
            "keepster-1.2.3-rc.1-x86_64-unknown-linux-musl.tar.xz"
        );
        assert_eq!(listed.sha256, "ABCD", "the first match wins, as written");
    }

    #[test]
    fn a_target_with_no_line_is_said_to_have_no_build() {
        let sums = "aaaa  keepster-1.2.3-aarch64-apple-darwin.tar.xz\n";

        let refused = listed(sums, RELEASE, TARGET, ".tar.xz")
            .err()
            .expect("no build");

        assert!(
            refused.contains("the latest release has no build for x86_64-unknown-linux-musl"),
            "{refused}"
        );
    }

    #[test]
    fn a_version_that_is_not_one_is_refused_naming_the_archive() {
        let sums = "aaaa  keepster-nightly-x86_64-unknown-linux-musl.tar.xz\n";

        let refused = listed(sums, RELEASE, TARGET, ".tar.xz")
            .err()
            .expect("refused");

        assert!(
            refused.contains("keepster-nightly-x86_64-unknown-linux-musl.tar.xz"),
            "{refused}"
        );
    }

    #[test]
    fn a_file_hashed_in_binary_mode_is_read_without_its_mark() {
        let sums = "abcd *keepster-1.2.3-x86_64-pc-windows-msvc.zip\n";

        let listed = listed(sums, RELEASE, "x86_64-pc-windows-msvc", ".zip").expect("listed");

        assert_eq!(listed.archive, "keepster-1.2.3-x86_64-pc-windows-msvc.zip");
        assert_eq!(listed.version.to_string(), "1.2.3");
    }
}
