//! The command surface of the verbs that read a Root's history: `keepster log`, `cat`, `diff`,
//! `restore`, `export`, `find` and `grep`.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::Args;

/// Options of `keepster log`.
#[derive(Debug, Args)]
pub struct LogArgs {
    /// Only the Snapshots that changed this file. It also decides the Root, unless `--root` does.
    pub path: Option<PathBuf>,

    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the path, or the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Show at most this many Snapshots.
    #[arg(short = 'n', long, value_name = "N")]
    pub limit: Option<usize>,

    /// Only Snapshots taken at or before this moment: a timestamp, a local date and time, or a
    /// duration ago such as `2h`.
    #[arg(long, value_name = "WHEN", conflicts_with = "follow")]
    pub before: Option<String>,

    /// Only Snapshots taken after this moment, in the same forms as `--before`.
    #[arg(long, value_name = "WHEN")]
    pub after: Option<String>,

    /// Print the Snapshots as one JSON array of the daemon's own items — or, with `--follow`, one item
    /// per line.
    #[arg(long)]
    pub json: bool,

    /// Print the last Snapshots oldest first (10 unless `-n` says otherwise), then keep printing each new
    /// one as it is taken, until interrupted.
    #[arg(short = 'f', long)]
    pub follow: bool,
}

/// Options of `keepster cat`.
#[derive(Debug, Args)]
pub struct CatArgs {
    /// The file, as a path on this machine; it need not exist any more.
    pub path: PathBuf,

    /// Which Snapshot: `latest` (the default), `~N` for N Snapshots before it, a Snapshot's full
    /// identity, a timestamp or local date and time, or a duration ago such as `2h` — the last two
    /// meaning the Snapshot current at that moment.
    #[arg(short = 's', long, value_name = "SELECTOR")]
    pub snapshot: Option<String>,

    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the file.
    #[arg(short = 'r', long)]
    pub root: Option<String>,
}

/// Options of `keepster diff`.
#[derive(Debug, Args)]
pub struct DiffArgs {
    /// Only this file, as unified hunks; without it, a summary of every changed path. It also decides
    /// the Root, unless `--root` does.
    pub path: Option<PathBuf>,

    /// The older side, as `cat -s` takes it: `latest` (the default), `~N`, an identity, a moment or a
    /// duration ago.
    #[arg(long, value_name = "SELECTOR")]
    pub from: Option<String>,

    /// The newer side: `working` (the default) for the Working Tree as the next Snapshot would hold it,
    /// or a Snapshot as `--from` takes one.
    #[arg(long, value_name = "SELECTOR")]
    pub to: Option<String>,

    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the path, or the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Print every changed file's unified hunks rather than the summary.
    #[arg(short = 'p', long, conflicts_with = "json")]
    pub patch: bool,

    /// Print the daemon's structured answer.
    #[arg(long)]
    pub json: bool,

    /// Write the output to this file, byte for byte, rather than to standard output — which a shell
    /// such as Windows PowerShell 5.1 would re-encode.
    #[arg(short = 'o', long, value_name = "FILE")]
    pub output: Option<PathBuf>,
}

/// Options of `keepster restore`.
///
/// Restore overwrites and creates; it never deletes. The whole request is checked first, and a Safety
/// Snapshot of the current state is taken before anything is written, so the restore can be undone.
#[derive(Debug, Args)]
pub struct RestoreArgs {
    /// The files or directories to put back, as paths on this machine — they need not exist any more.
    /// The Root itself means every file of the Snapshot.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,

    /// Which Snapshot, as `cat -s` takes it: `latest` (the default), `~N`, an identity, a moment or a
    /// duration ago.
    #[arg(long, value_name = "SELECTOR")]
    pub from: Option<String>,

    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the first path.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Print what would happen to every file, and write nothing.
    #[arg(long)]
    pub dry_run: bool,

    /// Create directories that are not there.
    #[arg(long)]
    pub create_parents: bool,

    /// Replace something of another kind: a file where a directory is needed, a link or a special file.
    #[arg(long)]
    pub replace_type: bool,

    /// Replace a file that has other names; those names keep the old content.
    #[arg(long)]
    pub break_hardlinks: bool,

    /// Overwrite a file whose current content the Safety Snapshot cannot hold.
    #[arg(long)]
    pub overwrite_unrecoverable: bool,

    /// All four of the above. It answers no question about names.
    #[arg(long)]
    pub force: bool,

    /// What only the person can settle.
    #[command(flatten)]
    pub resolving: ResolutionArgs,

    /// Print the daemon's answer.
    #[arg(long)]
    pub json: bool,
}

/// The answers a Restore and an Export take to what only the person can settle.
#[derive(Debug, Args)]
pub struct ResolutionArgs {
    /// Of the files that are one file here, write this one and skip the others.
    #[arg(long, value_name = "PATH")]
    pub pick: Vec<PathBuf>,

    /// Write the file at PATH under NAME, in the same directory, where its own name cannot exist.
    #[arg(long, value_name = "PATH=NAME")]
    pub rename: Vec<OsString>,

    /// Where a name in another case is already there: `keep` it, or use the `snapshot`'s.
    #[arg(long, value_name = "PATH=keep|snapshot")]
    pub name_case: Vec<OsString>,

    /// Where a file's permission bits on disk are not the Snapshot's: take the `snapshot`'s, or `keep`
    /// those on disk — for every such file, or, as PATH=snapshot|keep, for one. For a Restore, defaults
    /// to the Root's `restore.modes` setting, which asks.
    #[arg(long, value_name = "snapshot|keep|PATH=snapshot|keep")]
    pub modes: Vec<OsString>,

    /// Skip each file still in the way, with its reason, and do the rest.
    #[arg(long)]
    pub skip_unresolvable: bool,

    /// Never ask: a confirmation or a resolution still missing is reported, and the exit code is 5.
    #[arg(long)]
    pub no_input: bool,
}

/// Options of `keepster export`.
#[derive(Debug, Args)]
pub struct ExportArgs {
    /// The files or directories to export, as paths on this machine — they need not exist any more.
    /// None, or the Root itself, is the whole Snapshot.
    pub paths: Vec<PathBuf>,

    /// Which Snapshot, as `cat -s` takes it: `latest` (the default), `~N`, an identity, a moment or a
    /// duration ago.
    #[arg(long, value_name = "SELECTOR")]
    pub from: Option<String>,

    /// The directory to write into, made if missing; each file goes at its path in the Root beneath it.
    #[arg(
        long,
        value_name = "DIR",
        required_unless_present = "archive",
        conflicts_with = "archive"
    )]
    pub to: Option<PathBuf>,

    /// Write one zip archive of the selection to FILE instead, as a browser downloads it.
    #[arg(long, value_name = "FILE")]
    pub archive: Option<PathBuf>,

    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the first path, or the working directory.
    #[arg(short = 'r', long)]
    pub root: Option<String>,

    /// Print what would happen to every file and how much it is, and write nothing.
    #[arg(long)]
    pub dry_run: bool,

    /// Write over what is already in the destination. Off by default: outside a Root nothing can bring
    /// it back.
    #[arg(long)]
    pub overwrite: bool,

    /// Replace something of another kind: a file where a directory is needed, a link or a special file.
    #[arg(long)]
    pub replace_type: bool,

    /// Write into a Watched Root, which captures what is written there.
    #[arg(long)]
    pub dest_in_root: bool,

    /// Inside a Root, overwrite what its Safety Snapshot cannot hold.
    #[arg(long)]
    pub overwrite_unrecoverable: bool,

    /// All four of the above. It answers no question about names.
    #[arg(long)]
    pub force: bool,

    /// What only the person can settle.
    #[command(flatten)]
    pub resolving: ResolutionArgs,

    /// Print the job's identity and end at once, rather than following it to its end.
    #[arg(long)]
    pub detach: bool,

    /// Print the daemon's answer.
    #[arg(long)]
    pub json: bool,
}

/// Options of `keepster find`.
#[derive(Debug, Args)]
pub struct FindArgs {
    /// A fragment of the path, matched anywhere in it — case-insensitively unless it has a capital.
    pub query: String,

    /// Read the query as an Include Rules pattern, as the configuration writes them: `**/*.env`.
    #[arg(long)]
    pub glob: bool,

    /// Search only this Root — a full identity, an unambiguous prefix of one, or a path. Repeatable;
    /// every Root when absent.
    #[arg(short = 'r', long)]
    pub root: Vec<String>,

    /// How many paths to list: 100 unless given, at most 1000.
    #[arg(long)]
    pub limit: Option<usize>,

    /// Print the daemon's answer.
    #[arg(long)]
    pub json: bool,
}

/// Options of `keepster grep`.
#[derive(Debug, Args)]
pub struct GrepArgs {
    /// What to find: a literal, matched case-insensitively unless it has a capital.
    pub pattern: String,

    /// Read the pattern as a regular expression.
    #[arg(long)]
    pub regex: bool,

    /// Which Root, as a full identity, an unambiguous prefix of one, or a path. Defaults to the Root
    /// holding the working directory.
    #[arg(short = 'r', long, conflicts_with = "all_roots")]
    pub root: Option<String>,

    /// Search every Root: every version each one holds is read, which the first line says the size of.
    #[arg(long)]
    pub all_roots: bool,

    /// Search only what is at or beneath this path, a file or directory of the Root.
    #[arg(long, value_name = "PATH", conflicts_with = "all_roots")]
    pub path: Option<PathBuf>,

    /// Print the daemon's stream as it arrives, one JSON object per line, verbatim.
    #[arg(long)]
    pub json: bool,
}
