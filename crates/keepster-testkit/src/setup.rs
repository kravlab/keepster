//! What a test's daemon is started with: its configuration, the directory it lives in and its control
//! channel.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use keepster_daemon::DaemonConfig;

use super::Options;

/// How a test's daemon over `base` is started.
pub(super) fn daemon_config(base: &Path, options: &Options) -> DaemonConfig {
    DaemonConfig {
        control_path: control_path(base),
        runtime_dir: base.to_path_buf(),
        // Any free port: tests run in parallel, and a fixed one would be taken by the first.
        loopback_port: Some(0),
        store_base: base.join("store"),
        config_path: Some(base.join("config.toml")),
        watch_ceiling: options.watch_ceiling,
        retry_after: options.retry_after,
        housekeeping: options.housekeeping,
        volumes: Some(Arc::clone(&options.volumes) as Arc<dyn keepster_daemon::Volumes>),
        // The log is the process's, and a test process runs many daemons: none writes a file.
        log: None,
    }
}

/// `path` with every link resolved, where the platform's paths allow it.
///
/// On Windows, canonicalising yields a verbatim `\\?\` path that much of the toolchain does not accept,
/// and the temporary directory there is no link, so it is used as it is.
pub(super) fn resolved(path: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        path.canonicalize()
            .expect("the temporary directory resolves")
    }

    #[cfg(not(unix))]
    {
        path.to_path_buf()
    }
}

/// The control channel for a daemon whose state lives in `base`.
///
/// A socket file on Unix, kept short because `sun_path` holds 104 bytes on macOS and 108 on Linux; a
/// named pipe on Windows, where a control channel is not a file and must be named `\\.\pipe\…`. The pipe
/// takes the temporary directory's own unique name, so parallel tests never share one, and a restart
/// over the same directory reuses it.
pub(super) fn control_path(base: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let unique = base
            .file_name()
            .expect("a temporary directory has a name")
            .to_string_lossy();
        PathBuf::from(format!(r"\\.\pipe\keepster-test-{unique}"))
    }

    #[cfg(not(windows))]
    {
        base.join("d.sock")
    }
}
