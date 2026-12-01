use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    BrunoCollection,
    BrunoRequest,
    PostmanCollection,
    PostmanEnvironment,
    Har,
    RepoScan,
    Unsupported,
}

impl SourceKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::BrunoCollection => "bruno collection",
            Self::BrunoRequest => "bruno request",
            Self::PostmanCollection => "postman collection",
            Self::PostmanEnvironment => "postman environment",
            Self::Har => "har archive",
            Self::RepoScan => "repo scan",
            Self::Unsupported => "unsupported",
        }
    }

    pub fn is_supported(self) -> bool {
        matches!(
            self,
            Self::BrunoCollection
                | Self::BrunoRequest
                | Self::PostmanCollection
                | Self::PostmanEnvironment
                | Self::Har
        )
    }
}

#[derive(Debug, Clone)]
pub struct ImportReport {
    pub path: PathBuf,
    pub source: SourceKind,
    pub name: String,
    pub requests: usize,
    pub folders: usize,
    pub environments: usize,
    pub warnings: Vec<String>,
}

impl ImportReport {
    pub fn summary(&self) -> String {
        format!(
            "{} · {} request(s), {} folder(s), {} environment(s)",
            self.source.label(),
            self.requests,
            self.folders,
            self.environments
        )
    }
}
