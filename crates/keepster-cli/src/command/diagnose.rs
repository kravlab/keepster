//! The command surface of `keepster diagnose`, which writes the diagnostics bundle for a bug report.

use std::path::PathBuf;

use clap::Args;

/// Options of `keepster diagnose`. There are none that choose what goes in: a bundle trimmed by a
/// flag would look exactly like a complete one (ADR 0013).
#[derive(Debug, Args)]
pub struct DiagnoseArgs {
    /// Print the inventory of what the bundle would hold, and write nothing.
    #[arg(long)]
    pub dry_run: bool,

    /// Where to write the bundle. Defaults to `keepster-diagnose-<moment>.zip` in the current
    /// directory; an existing file is never overwritten.
    #[arg(short, long, value_name = "PATH", conflicts_with = "dry_run")]
    pub output: Option<PathBuf>,
}
