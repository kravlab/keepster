//! The readers of a definition's program: the inverse of what writes it, and `None` wherever that cannot
//! be told for sure. They read text alone, so all of them are tested on every platform.

use std::path::{Path, PathBuf};

use super::*;

mod agent;
mod entry;
mod run;
mod task;
mod unit;

/// Paths of a Unix holding what a definition has to escape.
const UNIX_PATHS: [&str; 7] = [
    "/usr/bin/keepster",
    "/home/u/my programs/keepster",
    "/home/u/\"quoted\" 'twice'/keepster",
    "/home/u/back\\slash\\/keepster",
    "/home/u/100% %h %%/keepster",
    "/home/u/a & b <c> &amp; d/keepster",
    "/home/u/ключ $HOME ; # = >/keepster",
];
