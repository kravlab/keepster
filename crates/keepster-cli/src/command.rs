//! The command surface. It is a stable contract in its own right — subcommands, flags, exit codes and
//! `--json` shapes — because the CLI is one rendering of the API rather than a convenience wrapper
//! (ticket 07).

mod diagnose;
mod history;
mod pins;
mod roots;
mod supervised;
mod ui;

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

pub use diagnose::DiagnoseArgs;
pub use history::{
    CatArgs, DiffArgs, ExportArgs, FindArgs, GrepArgs, LogArgs, ResolutionArgs, RestoreArgs,
};
pub use pins::{PinArgs, PinsArgs, UnpinArgs};
pub use roots::{
    ForgetArgs, MoveArgs, PathModeArgs, PreviewArgs, PurgeArgs, ReconcileArgs, UnwatchArgs,
    WatchArgs,
};
pub use supervised::{InstallArgs, ServiceCommand, UninstallArgs, UpdateArgs};
pub use ui::{TokenCommand, UiArgs, UiCommand};

/// `keepster`, the one shipped command.
#[derive(Debug, Parser)]
#[command(name = "keepster", version, about = "Editor-independent file history")]
pub struct Cli {
    /// The daemon's control channel. Defaults to this platform's per-user runtime path; an explicit
    /// path serves an unusual layout and the test harness.
    #[arg(long, global = true, value_name = "PATH")]
    pub control_path: Option<PathBuf>,

    /// What to do.
    #[command(subcommand)]
    pub command: Command,
}

/// The subcommands this build understands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the daemon in the foreground. Started by the service manager, not by hand: ticket 05 keeps
    /// exactly one kind of running daemon, the supervised kind.
    Daemon,

    /// Report whether work is being captured right now.
    Status(StatusArgs),

    /// Put a directory under history.
    Watch(WatchArgs),

    /// List the Watched Roots.
    Roots,

    /// Stop watching a directory, or every one. Its history is kept unless a purge is asked for.
    Unwatch(UnwatchArgs),

    /// Erase a Root's history, or every Root's, and keep watching: the next capture starts it over.
    Purge(PurgeArgs),

    /// Record that a Watched Root's directory has moved.
    Move(MoveArgs),

    /// Capture the Root's current contents now.
    Snapshot(SnapshotArgs),

    /// List a Root's Snapshots, newest first — or the ones that changed a path.
    Log(LogArgs),

    /// Write one captured version of a file to standard output.
    Cat(CatArgs),

    /// Show what changed between a Snapshot and another Snapshot or the Working Tree.
    Diff(DiffArgs),

    /// Put a Snapshot's versions of files back over the Working Tree.
    Restore(RestoreArgs),

    /// Write a Snapshot's versions of files into another directory, or into one zip archive, leaving the
    /// Working Tree untouched.
    Export(ExportArgs),

    /// Find a path by a fragment of its name in every Root's history — a file long deleted included.
    Find(FindArgs),

    /// Find text in every version a Root's history holds, when you remember the code but not the file.
    Grep(GrepArgs),

    /// Say whether a path is captured, and which rule at which level decided it.
    Explain(ExplainArgs),

    /// Show what a Snapshot of a directory would hold right now, grouped by the rule that decided —
    /// for a Root, or for a directory before it is watched. Captures nothing.
    Preview(PreviewArgs),

    /// Show a Root's effective configuration, and the level that set each key.
    Config(ConfigArgs),

    /// Compare a Root's Working Tree against its latest Snapshot now, and capture what differs.
    Reconcile(ReconcileArgs),

    /// Pin a Snapshot, so that it survives Retention unconditionally until it is unpinned.
    Pin(PinArgs),

    /// Give a pinned Snapshot back to Retention.
    Unpin(UnpinArgs),

    /// List a Root's pinned Snapshots, newest first.
    Pins(PinsArgs),

    /// Run a Maintenance Pass over a Root now, reclaiming what Retention removed, as a job.
    Maintain(MaintainArgs),

    /// Report a job: where it is, and how it ended.
    Job(JobArgs),

    /// Remove every version of a path from the Root's whole history, when a secret was captured.
    /// Irreversible; the files on disk are not touched.
    Forget(ForgetArgs),

    /// Open the web UI in a browser, signed in — or, with `token rotate`, end every browser session.
    Ui(UiArgs),

    /// Register the daemon with this platform's service manager — a systemd user unit, a LaunchAgent,
    /// or a Scheduled Task at logon — start it, and check that it answers; and start the tray at every
    /// graphical login. Needs no administrator rights.
    Install(InstallArgs),

    /// Stop the daemon and remove what `keepster install` created. History, Roots and configuration are
    /// left as they are unless a flag below asks, with `--yes`, for them to be erased.
    Uninstall(UninstallArgs),

    /// Update Keepster to the latest release, or to the one `--version` names.
    ///
    /// The release is checked against its `SHA256SUMS` and put in place of the running `keepster` and the
    /// tray beside it; a latest release that is not newer changes nothing. Then the daemon is restarted,
    /// when its autostart is installed and runs this `keepster`, and the tray, when there is one and its
    /// autostart does not run another. When the new daemon does not come up, the update is undone.
    ///
    /// `--version` may name an older release. Going back to one needs `--yes`: history written in a newer
    /// store or Segment format stays unreadable to it.
    ///
    /// Releases come from the project's GitHub releases. `KEEPSTER_RELEASES_URL` names another place, an
    /// `https://` or `file://` URL with the same layout: `latest/download/SHA256SUMS` and
    /// `download/v<version>/<file>`.
    Update(UpdateArgs),

    /// Start, stop or inspect the daemon through its service manager.
    #[command(subcommand)]
    Service(ServiceCommand),

    /// Show the daemon's log level, raise it for a while, or end a raise. A raise always ends by
    /// itself: `keepster log-level debug --for 30m`.
    LogLevel(LogLevelArgs),

    /// Mute the tray's notifications for a while. Alarms are still raised, and `status` shows them and
    /// the mute; a mute always ends by itself: `keepster mute --for 2h`.
    Mute(MuteArgs),

    /// Lift a mute now.
    Unmute,

    /// Write a diagnostics bundle for a bug report into one local zip, after printing what is in it
    /// and what each file discloses. Paths are included as they are; nothing is ever sent anywhere.
    Diagnose(DiagnoseArgs),
}

/// Options of `keepster log-level`.
#[derive(Debug, Args)]
pub struct LogLevelArgs {
    /// The level to raise to: `error`, `warn`, `info`, `debug` or `trace`.
    #[arg(requires = "duration", conflicts_with = "reset")]
    pub level: Option<String>,

    /// How long the raise lasts, such as `30m` or `2h`; then the configured level is back.
    #[arg(long = "for", value_name = "DURATION", requires = "level")]
    pub duration: Option<String>,

    /// End a raise now.
    #[arg(long)]
    pub reset: bool,
}

/// Options of `keepster mute`.
#[derive(Debug, Args)]
pub struct MuteArgs {
    /// How long, in whole minutes, such as `30m` or `2h`: at most a day. An hour when not given.
    #[arg(long = "for", value_name = "DURATION")]
    pub duration: Option<String>,
}

/// Options of `keepster maintain`.
#[derive(Debug, Args)]
pub struct MaintainArgs {
    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Print the job's identity and end at once, rather than following it to its end.
    #[arg(long)]
    pub detach: bool,
}

/// Options of `keepster job`.
#[derive(Debug, Args)]
pub struct JobArgs {
    /// The job's identity, as `--detach` printed it.
    pub id: String,

    /// Print the daemon's answer as JSON, verbatim.
    #[arg(long)]
    pub json: bool,
}

/// Options of `keepster config`.
#[derive(Debug, Args)]
pub struct ConfigArgs {
    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Print the daemon's answer as JSON, verbatim.
    #[arg(long)]
    pub json: bool,
}

/// Options of `keepster explain`.
#[derive(Debug, Args)]
pub struct ExplainArgs {
    /// The path, as a path on this machine; it need not exist.
    pub path: PathBuf,

    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the path.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Print the daemon's answer as JSON, verbatim.
    #[arg(long)]
    pub json: bool,
}

/// Options of `keepster snapshot`.
#[derive(Debug, Args)]
pub struct SnapshotArgs {
    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,
}

/// Options of `keepster status`.
#[derive(Debug, Args)]
pub struct StatusArgs {
    /// Print the daemon's status payload as JSON, verbatim.
    #[arg(long)]
    pub json: bool,
}
