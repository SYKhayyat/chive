use std::path::PathBuf;

use thiserror::Error;

/// A chive runtime error. The variant maps to an exit code.
#[derive(Debug, Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("parse error in {path}: {detail}")]
    Parse { path: PathBuf, detail: String },

    #[error("catalog is invalid: {0}")]
    Catalog(String),

    #[error("config is invalid: {0}")]
    Config(String),

    #[error("the recipe library is invalid: {0}")]
    Library(String),

    #[error("no catalog found; run `chive scan` first, or `chive import` a catalog")]
    MissingCatalog,

    #[error("refused: {0}")]
    Refused(String),
}

impl Error {
    /// The process exit code for this error.
    pub fn exit_code(&self) -> i32 {
        match self {
            Error::Refused(_) => 3,
            Error::MissingCatalog => 4,
            _ => 1,
        }
    }

    pub fn parse(path: PathBuf, detail: impl Into<String>) -> Self {
        Error::Parse {
            path,
            detail: detail.into(),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
