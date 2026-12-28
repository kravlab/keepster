//! Opening a releases' file, telling one that is not there from one that could not be reached.

use std::fs::File;
use std::io::{ErrorKind, Read};

use super::{Releases, Source};

/// Why a file of the releases could not be fetched.
#[derive(Debug, PartialEq)]
pub(in crate::update) struct Unfetched {
    /// What a person is told of it.
    pub(in crate::update) why: String,
    /// Whether the releases answered that they hold no such file: a `file://` root whose folder does
    /// not exist answers nothing, and is out of reach.
    pub(in crate::update) missing: bool,
}

impl Releases {
    /// `file`, a path within the releases' layout, opened for reading.
    pub(in crate::update) fn open(&self, file: &str) -> Result<Box<dyn Read>, Unfetched> {
        match &self.source {
            Source::Folder(folder) => match File::open(folder.join(file)) {
                Ok(opened) => Ok(Box::new(opened)),
                Err(error) => Err(Unfetched {
                    missing: error.kind() == ErrorKind::NotFound && folder.is_dir(),
                    why: self.unfetched(file, error),
                }),
            },
            Source::Https(agent) => match agent.get(self.location(file)).call() {
                Ok(response) => Ok(Box::new(response.into_body().into_reader())),
                Err(error) => Err(Unfetched {
                    missing: matches!(error, ureq::Error::StatusCode(404)),
                    why: self.unfetched(file, error),
                }),
            },
        }
    }
}
