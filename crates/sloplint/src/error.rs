use std::io;
use std::path::{Path, PathBuf};

use sloplint_core::ConfigError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RunError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("path is outside the project root: {}", path.display())]
    PathOutsideRoot { path: PathBuf },
    #[error("path not found: {}", path.display())]
    PathNotFound { path: PathBuf },
    #[error("project root is not a directory: {}", path.display())]
    NotADirectory { path: PathBuf },
    #[error("baseline file not found: {}; run 'sloplint baseline'", path.display())]
    BaselineMissing { path: PathBuf },
    #[error("baseline path is outside the project root: {}", path.display())]
    BaselineOutsideRoot { path: PathBuf },
    #[error("baseline {}: {message}", path.display())]
    BaselineCorrupt { path: PathBuf, message: String },
    #[error("baseline {} records no severity; run 'sloplint baseline' to refresh it before using ratchet-severity mode", path.display())]
    BaselineUngraded { path: PathBuf },
    #[error("{} exists and is not a sloplint baseline that can be replaced; refusing to overwrite it (choose a different project.baseline path)", path.display())]
    NotABaseline { path: PathBuf },
    #[error("baseline destination {} is a {role} file that the run analyzes; choose a path outside analysis, such as a JSON file in an excluded or data directory", path.display())]
    BaselineIsInput { path: PathBuf, role: &'static str },
    #[error("{} already exists", path.display())]
    ConfigExists { path: PathBuf },
    #[error("cannot record a baseline: {} {reason}; repair the run and retry", path.display())]
    BaselineIncomplete {
        path: PathBuf,
        reason: &'static str,
    },
}

impl RunError {
    pub fn exit_code(&self) -> u8 {
        match self {
            RunError::Io { .. } => 3,
            _ => 2,
        }
    }
}

pub fn io_error(path: &Path, source: io::Error) -> RunError {
    RunError::Io {
        path: path.to_path_buf(),
        source,
    }
}
