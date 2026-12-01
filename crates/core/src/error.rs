use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum ImportError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Parse {
        path: Option<PathBuf>,
        line: Option<usize>,
        message: String,
    },
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    Unsupported {
        message: String,
    },
}

impl ImportError {
    pub fn io(path: impl AsRef<Path>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }

    pub fn parse(path: Option<&Path>, line: Option<usize>, message: impl Into<String>) -> Self {
        Self::Parse {
            path: path.map(Path::to_path_buf),
            line,
            message: message.into(),
        }
    }

    pub fn json(path: impl AsRef<Path>, source: serde_json::Error) -> Self {
        Self::Json {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::Unsupported {
            message: message.into(),
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(formatter, "cannot read {}: {source}", path.display())
            }
            Self::Parse {
                path,
                line,
                message,
            } => match (path, line) {
                (Some(path), Some(line)) => {
                    write!(formatter, "{}:{line}: {message}", path.display())
                }
                (Some(path), None) => write!(formatter, "{}: {message}", path.display()),
                (None, Some(line)) => write!(formatter, "line {line}: {message}"),
                (None, None) => formatter.write_str(message),
            },
            Self::Json { path, source } => {
                write!(formatter, "invalid JSON in {}: {source}", path.display())
            }
            Self::Unsupported { message } => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Json { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ImportError;
    use std::path::Path;

    #[test]
    fn renders_path_and_line() {
        let error = ImportError::parse(Some(Path::new("a.bru")), Some(7), "unterminated block");
        assert_eq!(error.to_string(), "a.bru:7: unterminated block");
    }

    #[test]
    fn renders_without_location() {
        let error = ImportError::unsupported("unknown format");
        assert_eq!(error.to_string(), "unknown format");
    }
}
