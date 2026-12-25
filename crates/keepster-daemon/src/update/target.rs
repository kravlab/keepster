//! The release target built for a platform, and the platforms that have one.

/// The release target for the platform `os` and `arch` name, as `std::env::consts` names them: the
/// targets `release.yml` builds and the install scripts pick.
pub(super) fn release_target(os: &str, arch: &str) -> Result<&'static str, String> {
    match (os, arch) {
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Ok("aarch64-unknown-linux-musl"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("windows", "x86_64") => Ok("x86_64-pc-windows-msvc"),
        _ => Err(format!(
            "no release build for {os} {arch}; there are builds for Linux x86_64 and aarch64, macOS \
             arm64 and Windows x64"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_platform_with_a_release_maps_to_its_target() {
        for (os, arch, expected) in [
            ("linux", "x86_64", "x86_64-unknown-linux-musl"),
            ("linux", "aarch64", "aarch64-unknown-linux-musl"),
            ("macos", "aarch64", "aarch64-apple-darwin"),
            ("windows", "x86_64", "x86_64-pc-windows-msvc"),
        ] {
            assert_eq!(release_target(os, arch), Ok(expected), "{os} {arch}");
        }
    }

    #[test]
    fn a_platform_with_no_release_is_refused_naming_those_that_have_one() {
        for (os, arch) in [
            ("macos", "x86_64"),
            ("linux", "riscv64"),
            ("freebsd", "x86_64"),
        ] {
            let refused = release_target(os, arch).expect_err("no release");

            assert!(refused.contains(&format!("{os} {arch}")), "{refused}");
            for supported in ["Linux x86_64 and aarch64", "macOS arm64", "Windows x64"] {
                assert!(refused.contains(supported), "{refused}");
            }
        }
    }
}
