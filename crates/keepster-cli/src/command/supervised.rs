//! The command surface of the verbs that act on the installation through the platform: `keepster
//! install`, `keepster uninstall`, `keepster update` and `keepster service`.

use clap::{Args, Subcommand};

/// The subcommands of `keepster service`.
#[derive(Debug, Subcommand)]
pub enum ServiceCommand {
    /// Ask the service manager to start the daemon.
    Start,

    /// Ask the service manager to stop the daemon. It stays stopped until it is started, or until the
    /// next login.
    Stop,

    /// Ask the service manager to stop the daemon and start it again, as a change only a restart
    /// applies needs.
    Restart,

    /// Say whether autostart is installed, whether the daemon is running, and whether coverage
    /// survives logout.
    Status,
}

/// Options of `keepster install`.
#[derive(Debug, Args)]
pub struct InstallArgs {
    /// Declare that this machine has no web UI: when this creates the global configuration, it writes
    /// the loopback listener off. An existing configuration is never rewritten.
    #[arg(long)]
    pub no_web_ui: bool,

    /// Install no tray: nothing shows the daemon's state at a glance, and nothing notifies when
    /// coverage stops.
    #[arg(long)]
    pub no_tray: bool,
}

/// Options of `keepster update`.
#[derive(Debug, Clone, Default, Args)]
pub struct UpdateArgs {
    /// Install the release of this version, such as `0.2.0`, instead of the latest.
    #[arg(long, value_name = "VERSION")]
    pub version: Option<String>,

    /// Consent to going back to an older release that `--version` names: history written in a newer
    /// store or Segment format stays unreadable to it.
    #[arg(long)]
    pub yes: bool,
}

/// Options of `keepster uninstall`. No install or uninstall path erases anything on its own (ticket 68):
/// each flag selects what to erase, and `--yes` consents to it separately.
#[derive(Debug, Args)]
pub struct UninstallArgs {
    /// Also erase every Root's captured history. Watched Roots stay registered and start over; a Root
    /// no longer watched, which has nothing but its history, is erased whole.
    #[arg(long)]
    pub history: bool,

    /// Also stop watching every Root. Each one's history is kept, its last state pinned, as `unwatch`
    /// leaves it.
    #[arg(long)]
    pub roots: bool,

    /// Also erase everything Keepster keeps for this user: every Root and its history, the
    /// configuration, the web UI's preferences and the logs.
    #[arg(long, conflicts_with_all = ["history", "roots"])]
    pub purge: bool,

    /// Consent to an irreversible operation. Kept separate from selecting one.
    #[arg(long)]
    pub yes: bool,
}
