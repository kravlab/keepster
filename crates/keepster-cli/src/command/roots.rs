//! The command surface of the verbs that act on a Root, or on a directory before it becomes one:
//! `keepster watch`, `preview`, `unwatch`, `purge`, `move`, `reconcile` and `forget`.

use std::path::PathBuf;

use clap::Args;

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
