//! Where releases are fetched from, laid out as GitHub's, and the fetching.

use std::ffi::OsString;
use std::fmt::Display;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use percent_encoding::percent_decode_str;
use rustls::RootCertStore;
use rustls::pki_types::CertificateDer;
use ureq::Agent;
use ureq::tls::{Certificate, RootCerts, TlsConfig};

/// The releases' root when `KEEPSTER_RELEASES_URL` does not name another, as the install scripts have it.
const DEFAULT_ROOT: &str = "https://github.com/kravlab/keepster/releases";

/// How long a connection, its TLS handshake included, has to be made.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a server that was asked has to begin its answer.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
/// How long an answer's body has to arrive whole: an archive is some megabytes, on any line.
const BODY_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// A releases' root.
pub(super) struct Releases {
    /// The root's URL, with no slash at its end.
    url: String,
    /// What the URL's files are read from.
    source: Source,
}

/// Where a releases' root is.
enum Source {
    /// The folder a `file://` root names.
    Folder(PathBuf),
    /// The client an `https://` root is asked with.
    Https(Agent),
}

impl Releases {
    /// The root `setting`, the value of `KEEPSTER_RELEASES_URL`, names; unset or empty, the project's.
    pub(super) fn from_setting(setting: Option<OsString>) -> Result<Self, String> {
        let url = match setting.filter(|setting| !setting.is_empty()) {
            None => DEFAULT_ROOT.to_owned(),
            Some(setting) => setting.into_string().map_err(|setting| {
                format!("KEEPSTER_RELEASES_URL is not valid UTF-8: {setting:?}")
            })?,
        };
        let source = match url.strip_prefix("file://") {
            Some(rest) => Source::Folder(local_folder(rest, cfg!(windows))?),
            None if url.starts_with("https://") => Source::Https(native_client()?),
            None => {
                return Err(format!(
                    "KEEPSTER_RELEASES_URL is {url}, which is neither an https:// nor a file:// URL"
                ));
            }
        };
        Ok(Self {
            url: url.trim_end_matches('/').to_owned(),
            source,
        })
    }

    /// `file`, a path within the releases' layout, opened for reading.
    pub(super) fn open(&self, file: &str) -> Result<Box<dyn Read>, String> {
        match &self.source {
            Source::Folder(folder) => match File::open(folder.join(file)) {
                Ok(opened) => Ok(Box::new(opened)),
                Err(error) => Err(self.unfetched(file, error)),
            },
            Source::Https(agent) => match agent.get(self.location(file)).call() {
                Ok(response) => Ok(Box::new(response.into_body().into_reader())),
                Err(error) => Err(self.unfetched(file, error)),
            },
        }
    }

    /// What a person is told when `file`, a path within the releases' layout, could not be fetched,
    /// `why` being the reason.
    pub(super) fn unfetched(&self, file: &str, why: impl Display) -> String {
        format!("could not fetch {}: {why}", self.location(file))
    }

    /// The URL of `file`, a path within the releases' layout.
    pub(super) fn location(&self, file: &str) -> String {
        format!("{}/{file}", self.url)
    }
}

/// The HTTPS client trusting what this machine trusts. It takes its proxy from the environment.
fn native_client() -> Result<Agent, String> {
    let loaded = rustls_native_certs::load_native_certs();
    client(loaded.certs).map_err(|refused| {
        loaded
            .errors
            .iter()
            .fold(refused, |said, error| format!("{said}; {error}"))
    })
}

/// The HTTPS client, trusting `roots` alone. A redirect to plain HTTP is refused as a plain URL is.
fn client(roots: Vec<CertificateDer<'static>>) -> Result<Agent, String> {
    let (usable, _) = RootCertStore::empty().add_parsable_certificates(roots.iter().cloned());
    if usable == 0 {
        return Err("this machine has no usable TLS root certificates".to_owned());
    }
    let roots: Vec<Certificate<'static>> = roots
        .iter()
        .map(|root| Certificate::from_der(root).to_owned())
        .collect();
    #[expect(
        deprecated,
        reason = "ring is deprecated for lacking post-quantum key exchange; kept because it keeps aws-lc's C library out of the static release builds"
    )]
    let provider = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::new_with_certs(&roots))
        .unversioned_rustls_crypto_provider(Arc::new(provider))
        .build();

    Ok(Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(RESPONSE_TIMEOUT))
        .timeout_recv_body(Some(BODY_TIMEOUT))
        .tls_config(tls)
        .build()
        .into())
}

/// The folder a `file://` URL names, `rest` being what follows the scheme. A drive's letter is
/// written after a slash, `/C:/x`, and another host is a Windows share: elsewhere it names nothing.
fn local_folder(rest: &str, windows: bool) -> Result<PathBuf, String> {
    let start = rest.find('/').unwrap_or(rest.len());
    let (host, path) = rest.split_at(start);
    let decoded = percent_decode_str(path)
        .decode_utf8()
        .map_err(|_| format!("file://{rest} does not name a path in UTF-8"))?;
    if !(host.is_empty() || host.eq_ignore_ascii_case("localhost")) {
        return if windows {
            Ok(PathBuf::from(format!("//{host}{decoded}")))
        } else {
            Err(format!("file://{rest} names another machine, {host}"))
        };
    }
    let drive = windows && decoded.as_bytes().get(2) == Some(&b':');

    Ok(PathBuf::from(if drive { &decoded[1..] } else { &*decoded }))
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn a_file_url_names_its_folder_percent_decoded() {
        for (windows, rest, folder) in [
            (false, "/tmp/fake%20releases", "/tmp/fake releases"),
            (false, "localhost/tmp/x", "/tmp/x"),
            (true, "/C:/Keepster%20releases", "C:/Keepster releases"),
            (true, "localhost/C:/x", "C:/x"),
            (true, "server/share/x", "//server/share/x"),
        ] {
            assert_eq!(
                local_folder(rest, windows).as_deref(),
                Ok(Path::new(folder)),
                "{rest}"
            );
        }
    }

    #[test]
    fn a_file_url_naming_another_machine_is_refused_off_windows() {
        let refused = local_folder("server/share", false).expect_err("another machine");

        assert!(refused.contains("server"), "{refused}");
    }

    /// The releases named by `KEEPSTER_RELEASES_URL` set to `setting`.
    fn named(setting: &str) -> Releases {
        Releases::from_setting(Some(setting.into())).expect("a releases root")
    }

    #[test]
    fn with_no_setting_the_releases_are_the_projects_on_github() {
        for setting in [None, Some(OsString::new())] {
            let releases = Releases::from_setting(setting).expect("the default");

            assert_eq!(
                releases.location("latest/download/SHA256SUMS"),
                "https://github.com/kravlab/keepster/releases/latest/download/SHA256SUMS"
            );
        }
    }

    #[test]
    fn a_setting_names_the_root_and_its_trailing_slash_is_dropped() {
        for root in ["https://example.com/r", "file:///tmp/rel"] {
            assert_eq!(
                named(&format!("{root}/")).location("a/b"),
                format!("{root}/a/b")
            );
        }
    }

    #[test]
    fn a_root_that_is_neither_https_nor_a_file_is_refused() {
        for setting in ["http://example.com/r", "ftp://example.com/r", "/tmp/rel"] {
            let refused = Releases::from_setting(Some(setting.into()))
                .err()
                .expect("refused");

            assert!(
                refused.contains(setting)
                    && refused.contains("neither an https:// nor a file:// URL"),
                "{refused}"
            );
        }
    }

    /// The `file://` URL of `folder`.
    pub(in crate::update) fn file_url(folder: &Path) -> String {
        let path = folder.display().to_string().replace('\\', "/");
        format!("file:///{}", path.trim_start_matches('/'))
    }

    #[test]
    fn a_file_of_a_file_root_is_read_from_its_folder() {
        let folder = tempfile::tempdir().expect("a folder");
        std::fs::create_dir_all(folder.path().join("latest/download")).expect("the layout");
        std::fs::write(folder.path().join("latest/download/SHA256SUMS"), "sums").expect("a file");
        let releases = named(&file_url(folder.path()));

        let mut read = String::new();
        releases
            .open("latest/download/SHA256SUMS")
            .expect("there")
            .read_to_string(&mut read)
            .expect("read");

        assert_eq!(read, "sums");
    }

    #[test]
    fn https_with_no_usable_root_certificate_says_so() {
        for certificates in [Vec::new(), vec![CertificateDer::from(b"not one".to_vec())]] {
            let refused = client(certificates).expect_err("no roots");

            assert!(
                refused.contains("no usable TLS root certificates"),
                "{refused}"
            );
        }
    }

    #[test]
    fn https_never_goes_to_plain_http_as_a_redirect_might_ask() {
        let agent = client(rustls_native_certs::load_native_certs().certs).expect("a client");

        let refused = agent
            .get("http://127.0.0.1:9/")
            .call()
            .expect_err("refused");

        assert!(
            matches!(refused, ureq::Error::RequireHttpsOnly(_)),
            "{refused}"
        );
    }

    #[test]
    fn a_file_that_cannot_be_fetched_is_named_with_the_reason() {
        let folder = tempfile::tempdir().expect("a folder");
        // Nothing listens on the discard port, and an empty folder holds nothing.
        for root in [file_url(folder.path()), "https://127.0.0.1:9/r".to_owned()] {
            let refused = named(&root).open("latest/x").err().expect("unreachable");

            let why = refused.strip_prefix(&format!("could not fetch {root}"));
            let why = why.and_then(|rest| rest.split_once("latest/x: "));
            assert!(why.is_some_and(|(_, why)| !why.is_empty()), "{refused}");
        }
    }
}
