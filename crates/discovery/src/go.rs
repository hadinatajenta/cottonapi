#[cfg(test)]
use std::path::Path;

use cottonapi_core::Request;

use crate::go_infer;
use crate::scan::SourceFile;
#[cfg(test)]
use crate::scan::FileKind;

#[cfg(test)]
pub fn extract(
    path: &Path,
    relative: &str,
    repo_base: Option<&str>,
) -> (Vec<Request>, Vec<String>) {
    let file = SourceFile {
        path: path.to_path_buf(),
        relative: relative.to_string(),
        kind: FileKind::Go,
    };
    extract_files(&[file], repo_base)
}

pub fn extract_files(
    files: &[SourceFile],
    repo_base: Option<&str>,
) -> (Vec<Request>, Vec<String>) {
    go_infer::extract_files(files, repo_base)
}

#[cfg(test)]
#[path = "go_tests.rs"]
mod tests;
