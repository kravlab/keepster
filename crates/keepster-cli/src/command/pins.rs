//! The command surface of the verbs that act on pins: `keepster pin`, `keepster unpin` and `keepster
//! pins`.

use clap::Args;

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
