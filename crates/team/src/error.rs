use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeamError {
    InvalidName(String),
    InvalidPath(String),
    Io(String),
    Store(String),
    Merge(String),
    Permission(String),
}

pub type TeamResult<T> = Result<T, TeamError>;

impl fmt::Display for TeamError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TeamError::InvalidName(name) => write!(formatter, "invalid name: {name}"),
            TeamError::InvalidPath(path) => write!(formatter, "invalid path: {path}"),
            TeamError::Io(message) => write!(formatter, "io error: {message}"),
            TeamError::Store(message) => write!(formatter, "store error: {message}"),
            TeamError::Merge(message) => write!(formatter, "merge error: {message}"),
            TeamError::Permission(message) => write!(formatter, "permission denied: {message}"),
        }
    }
}

impl std::error::Error for TeamError {}
