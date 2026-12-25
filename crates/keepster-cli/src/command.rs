//! The command surface. It is a stable contract in its own right — subcommands, flags, exit codes and
//! `--json` shapes — because the CLI is one rendering of the API rather than a convenience wrapper
//! (ticket 07).

mod diagnose;
mod history;
mod supervised;

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

pub use diagnose::DiagnoseArgs;
pub use history::{
    CatArgs, DiffArgs, ExportArgs, FindArgs, GrepArgs, LogArgs, ResolutionArgs, RestoreArgs,
};
pub use supervised::{InstallArgs, ServiceCommand, UninstallArgs};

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

    /// Install the latest release in place of the running `keepster` and the tray beside it, when it is
    /// newer. Starts and restarts nothing.
    Update,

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

/// Options of `keepster ui`.
#[derive(Debug, Args)]
pub struct UiArgs {
    /// Print the address to open instead of opening a browser. It holds a single-use code, which the
    /// first browser to open it spends.
    #[arg(long)]
    pub no_browser: bool,

    /// What else to do with the browser's way in.
    #[command(subcommand)]
    pub command: Option<UiCommand>,
}

/// The subcommands of `keepster ui`.
#[derive(Debug, Subcommand)]
pub enum UiCommand {
    /// The loopback listener's token.
    #[command(subcommand)]
    Token(TokenCommand),
}

/// The subcommands of `keepster ui token`.
#[derive(Debug, Subcommand)]
pub enum TokenCommand {
    /// Replace the token, ending every browser session it opened. Restarting the daemon does too.
    Rotate,
}

/// Options of `keepster forget`.
#[derive(Debug, Args)]
pub struct ForgetArgs {
    /// What to remove, as an exclude pattern relative to the Root: `.env`, `secrets/`, `*.pem`.
    pub glob: String,

    /// Keep it out of history from now on — right for a file that still holds the secret.
    #[arg(long, conflicts_with = "keep_watching")]
    pub exclude: bool,

    /// Go on capturing it — right only once the file no longer holds the secret.
    #[arg(long)]
    pub keep_watching: bool,

    /// Confirm without being asked: this cannot be undone.
    #[arg(long)]
    pub yes: bool,

    /// Never ask; refuse instead when the command line does not say everything.
    #[arg(long)]
    pub no_input: bool,

    /// Print the job's identity and end at once, rather than following it to its end.
    #[arg(long)]
    pub detach: bool,

    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,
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

/// Options of `keepster pin`.
#[derive(Debug, Args)]
pub struct PinArgs {
    /// Which Snapshot, as `cat -s` takes it: `latest` (the default), `~N`, an identity, a moment or a
    /// duration ago.
    #[arg(value_name = "SELECTOR")]
    pub snapshot: Option<String>,

    /// Which Root, as a full identity — of a Root no longer watched too — an unambiguous prefix of one,
    /// or a path. Defaults to the Root holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,
}

/// Options of `keepster unpin`.
#[derive(Debug, Args)]
pub struct UnpinArgs {
    /// Which Snapshot, as `cat -s` takes it: `latest`, `~N`, an identity, a moment or a duration ago.
    #[arg(value_name = "SELECTOR")]
    pub snapshot: String,

    /// Which Root, as a full identity — of a Root no longer watched too — an unambiguous prefix of one,
    /// or a path. Defaults to the Root holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,
}

/// Options of `keepster pins`.
#[derive(Debug, Args)]
pub struct PinsArgs {
    /// Which Root, as a full identity — of a Root no longer watched too — an unambiguous prefix of one,
    /// or a path. Defaults to the Root holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Print the pinned Snapshots as JSON, as the timeline items are.
    #[arg(long)]
    pub json: bool,
}

/// Options of `keepster reconcile`.
#[derive(Debug, Args)]
pub struct ReconcileArgs {
    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Read every file, whatever the last pass observed — for a filesystem whose mtimes cannot be
    /// trusted.
    #[arg(long)]
    pub verify: bool,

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

/// Options of `keepster unwatch`.
#[derive(Debug, Args)]
pub struct UnwatchArgs {
    /// Which Root, as a full identity — with `--purge`, of a Root no longer watched too — an
    /// unambiguous prefix of one, or a path. Defaults to the Root holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Stop watching every Root instead. With `--purge`, every Root no longer watched is erased too.
    #[arg(long, conflicts_with = "root")]
    pub all: bool,

    /// Also erase the Root's captured history.
    #[arg(long)]
    pub purge: bool,

    /// Consent to an irreversible operation. Kept separate from selecting one.
    #[arg(long)]
    pub yes: bool,
}

/// Options of `keepster purge` (ticket 68).
#[derive(Debug, Args)]
pub struct PurgeArgs {
    /// Which Root, as a full identity — of a Root no longer watched too, which is erased whole — an
    /// unambiguous prefix of one, or a path. Defaults to the Root holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Erase every Root's history instead. A Root no longer watched, which has nothing but its
    /// history, is erased whole.
    #[arg(long, conflicts_with = "root")]
    pub all: bool,

    /// Consent to an irreversible operation. Kept separate from selecting one.
    #[arg(long)]
    pub yes: bool,
}

/// Options of `keepster move`.
#[derive(Debug, Args)]
pub struct MoveArgs {
    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Where the Root's directory is now.
    pub path: PathBuf,

    #[command(flatten)]
    pub path_mode: PathModeArgs,

    /// Never ask any question, whichever the command has; refuse instead when the command line does not
    /// say everything.
    #[arg(long)]
    pub no_input: bool,
}

/// What `keepster watch` and `keepster move` need to know when the path leads through a link: whether
/// the Root is the link or the real directory it leads to.
#[derive(Debug, Args)]
pub struct PathModeArgs {
    /// If the path leads through a link, use the link, following it when it is pointed elsewhere.
    #[arg(long, conflicts_with = "canonical")]
    pub keep_link: bool,

    /// If the path leads through a link, use the real directory it leads to now.
    #[arg(long)]
    pub canonical: bool,
}

/// Options of `keepster watch`.
#[derive(Debug, Args)]
pub struct WatchArgs {
    /// The directory to watch. Relative paths are resolved against the working directory.
    pub path: PathBuf,

    /// Show what watching it would capture, and watch nothing: `keepster preview`, under this name.
    #[arg(long)]
    pub dry_run: bool,

    /// Watch it without asking, even past what one Root is claimed to hold.
    #[arg(long)]
    pub yes: bool,

    #[command(flatten)]
    pub path_mode: PathModeArgs,

    /// Never ask any question, whichever the command has; refuse instead when the command line does not
    /// say everything.
    #[arg(long)]
    pub no_input: bool,
}

/// Options of `keepster preview`.
#[derive(Debug, Args)]
pub struct PreviewArgs {
    /// The directory; by default the Root holding the working directory, or else the working directory.
    pub path: Option<PathBuf>,

    /// `infinity` lists every path as well as the summary.
    #[arg(long)]
    pub depth: Option<String>,

    /// List every path of one class: `captured`, `excluded`, `withheld` or `unreadable`.
    #[arg(long)]
    pub only: Option<String>,

    /// Enter excluded directories to measure what they hold, which capture never does.
    #[arg(long)]
    pub measure_excluded: bool,

    /// How many of the largest entries to name on each side.
    #[arg(long)]
    pub top: Option<usize>,

    /// Print the daemon's stream as it arrives, one JSON object per line, verbatim.
    #[arg(long)]
    pub json: bool,
}

/// Options of `keepster status`.
#[derive(Debug, Args)]
pub struct StatusArgs {
    /// Print the daemon's status payload as JSON, verbatim.
    #[arg(long)]
    pub json: bool,
}
