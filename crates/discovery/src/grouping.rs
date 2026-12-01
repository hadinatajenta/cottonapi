use cottonapi_core::{Folder, Item, Request};
use std::collections::BTreeMap;

pub fn group_by_endpoint_prefix(requests: Vec<Request>) -> Vec<Item> {
    let mut folders: BTreeMap<String, Vec<Request>> = BTreeMap::new();
    let mut root_requests = Vec::new();

    for request in requests {
        let group = request
            .tags
            .iter()
            .find(|tag| !tag.trim().is_empty())
            .cloned()
            .or_else(|| endpoint_prefix(&request.url));
        match group {
            Some(name) => folders.entry(name).or_default().push(request),
            None => root_requests.push(request),
        }
    }

    let mut items: Vec<Item> = folders
        .into_iter()
        .map(|(name, requests)| {
            let mut folder = Folder::new(name);
            folder.items = requests
                .into_iter()
                .map(|request| Item::Request(Box::new(request)))
                .collect();
            Item::Folder(Box::new(folder))
        })
        .collect();

    items.extend(
        root_requests
            .into_iter()
            .map(|request| Item::Request(Box::new(request))),
    );

    items
}

pub fn request_identity(method: &str, url: &str) -> String {
    let path = normalized_path(url);
    format!("{} {path}", method.trim().to_ascii_uppercase())
}

fn normalized_path(url: &str) -> String {
    let path = request_path(url);
    let segments: Vec<&str> = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(|segment| if is_parameter_segment(segment) { "{}" } else { segment })
        .collect();
    format!("/{}", segments.join("/"))
}

fn is_parameter_segment(segment: &str) -> bool {
    (segment.starts_with(':') && segment.len() > 1)
        || (segment.starts_with('{') && segment.ends_with('}'))
        || (segment.starts_with('*') && segment.len() > 1)
}

pub fn endpoint_prefix(url: &str) -> Option<String> {
    let path = request_path(url);
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        if is_ignored_segment(segment) {
            continue;
        }
        if segment.contains('.') {
            return None;
        }
        return Some(segment.to_string());
    }
    None
}

fn request_path(url: &str) -> &str {
    let mut rest = url.trim();
    while let Some(stripped) = rest.strip_prefix("{{") {
        let Some(end) = stripped.find("}}") else {
            break;
        };
        rest = stripped[end + 2..].trim_start();
    }
    if let Some(scheme_end) = rest.find("://") {
        let after_scheme = &rest[scheme_end + 3..];
        rest = match after_scheme.find('/') {
            Some(path_start) => &after_scheme[path_start..],
            None => "/",
        };
    }
    rest.split(['?', '#']).next().unwrap_or(rest)
}

fn is_ignored_segment(segment: &str) -> bool {
    let normalized = segment.trim().to_ascii_lowercase();
    normalized == "api"
        || is_version_segment(&normalized)
        || (segment.starts_with("{{") && segment.ends_with("}}"))
}

fn is_version_segment(segment: &str) -> bool {
    match segment.strip_prefix('v') {
        Some(rest) => !rest.is_empty() && rest.chars().all(|character| character.is_ascii_digit()),
        None => false,
    }
}

#[cfg(test)]
#[path = "grouping_tests.rs"]
mod tests;
