use std::collections::{BTreeMap, BTreeSet, VecDeque};

use cottonapi_core::{Body, Collection, Folder, Item, KeyValue, Request, Variable};
use cottonapi_discovery::request_identity;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MergeReport {
    pub matched: usize,
    pub added: usize,
    pub preserved: usize,
}

pub fn merge_collection(existing: &Collection, refreshed: Collection) -> (Collection, MergeReport) {
    let mut refreshed = refreshed;
    let refreshed_keys = RefreshedKeys::new(&refreshed.root);
    let mut existing_requests = ExistingPool::new(&existing.root);
    let mut report = MergeReport::default();

    merge_folder(&mut refreshed.root, &mut existing_requests, &mut report);

    let preserved: Vec<Request> = existing_requests
        .into_unmatched()
        .into_iter()
        .filter(|request| {
            if request.source.is_none() {
                return true;
            }
            !refreshed_keys.contains(request)
        })
        .collect();
    report.preserved = preserved.len();
    refreshed.root.items.extend(
        preserved
            .into_iter()
            .map(|request| Item::Request(Box::new(request))),
    );

    (refreshed, report)
}

struct RefreshedKeys {
    exact: BTreeSet<String>,
    fallback: BTreeSet<(String, String, String)>,
}

impl RefreshedKeys {
    fn new(root: &Folder) -> Self {
        let mut keys = Self {
            exact: BTreeSet::new(),
            fallback: BTreeSet::new(),
        };
        keys.collect(root);
        keys
    }

    fn collect(&mut self, folder: &Folder) {
        for item in &folder.items {
            match item {
                Item::Request(request) => {
                    self.exact.insert(request_identity(
                        request.method.as_str(),
                        &request.url,
                    ));
                    if let Some(source) = &request.source {
                        self.fallback.insert(fallback_key(source, request));
                    }
                }
                Item::Folder(sub) => self.collect(sub),
            }
        }
    }

    fn contains(&self, request: &Request) -> bool {
        if self
            .exact
            .contains(&request_identity(request.method.as_str(), &request.url))
        {
            return true;
        }
        request
            .source
            .as_ref()
            .is_some_and(|source| self.fallback.contains(&fallback_key(source, request)))
    }
}

struct ExistingPool {
    entries: Vec<Option<Request>>,
    exact: BTreeMap<String, VecDeque<usize>>,
    fallback: BTreeMap<(String, String, String), VecDeque<usize>>,
}

impl ExistingPool {
    fn new(root: &Folder) -> Self {
        let mut pool = Self {
            entries: Vec::new(),
            exact: BTreeMap::new(),
            fallback: BTreeMap::new(),
        };
        pool.collect(root);
        pool
    }

    fn collect(&mut self, folder: &Folder) {
        for item in &folder.items {
            match item {
                Item::Request(request) => {
                    let request = request.as_ref().clone();
                    let index = self.entries.len();
                    self.exact
                        .entry(request_identity(request.method.as_str(), &request.url))
                        .or_default()
                        .push_back(index);
                    if let Some(source) = &request.source {
                        self.fallback
                            .entry(fallback_key(source, &request))
                            .or_default()
                            .push_back(index);
                    }
                    self.entries.push(Some(request));
                }
                Item::Folder(sub) => self.collect(sub),
            }
        }
    }

    fn take_exact(&mut self, request: &Request) -> Option<Request> {
        let key = request_identity(request.method.as_str(), &request.url);
        self.take_from_exact(&key)
    }

    fn take_fallback(&mut self, request: &Request) -> Option<Request> {
        let source = request.source.as_ref()?;
        let key = fallback_key(source, request);
        self.take_from_fallback(&key)
    }

    fn take_from_exact(&mut self, key: &str) -> Option<Request> {
        let indices = self.exact.get_mut(key)?;
        while let Some(index) = indices.pop_front() {
            if let Some(request) = self.entries[index].take() {
                return Some(request);
            }
        }
        None
    }

    fn take_from_fallback(&mut self, key: &(String, String, String)) -> Option<Request> {
        let indices = self.fallback.get_mut(key)?;
        while let Some(index) = indices.pop_front() {
            if let Some(request) = self.entries[index].take() {
                return Some(request);
            }
        }
        None
    }

    fn into_unmatched(self) -> Vec<Request> {
        self.entries.into_iter().flatten().collect()
    }
}

fn preferred_url(existing: &str, refreshed: &str) -> String {
    if existing.trim().is_empty() {
        return refreshed.to_string();
    }
    if refreshed.trim().is_empty() {
        return existing.to_string();
    }
    if existing.contains("{{") || existing.starts_with("http://") || existing.starts_with("https://")
    {
        return existing.to_string();
    }
    if refreshed.contains("{{")
        || refreshed.starts_with("http://")
        || refreshed.starts_with("https://")
    {
        return refreshed.to_string();
    }
    existing.to_string()
}

fn with_existing_base(existing: &str, refreshed: &str) -> String {
    if refreshed.contains("{{") || refreshed.starts_with("http://") || refreshed.starts_with("https://")
    {
        return refreshed.to_string();
    }
    if let Some(end) = existing.find("}}") {
        return format!("{}{}", &existing[..end + 2], refreshed);
    }
    if let Some(scheme) = existing.find("://") {
        let authority = &existing[scheme + 3..];
        let base_end = authority
            .find('/')
            .map(|index| scheme + 3 + index)
            .unwrap_or(existing.len());
        return format!("{}{}", &existing[..base_end], refreshed);
    }
    refreshed.to_string()
}

fn fallback_key(source: &str, request: &Request) -> (String, String, String) {
    let tail = request_identity("", &request.url)
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_string();
    (
        source.to_string(),
        request.method.as_str().to_ascii_uppercase(),
        tail,
    )
}

fn merge_folder(folder: &mut Folder, existing_requests: &mut ExistingPool, report: &mut MergeReport) {
    for item in &mut folder.items {
        match item {
            Item::Request(request) => {
                let exact = existing_requests.take_exact(request);
                let is_exact = exact.is_some();
                let matched = exact.or_else(|| existing_requests.take_fallback(request));
                match matched {
                    Some(existing) => {
                        let refreshed_url = request.url.clone();
                        let refreshed = std::mem::take(request.as_mut());
                        let mut merged = merge_request(&existing, refreshed);
                        if !is_exact {
                            merged.url = with_existing_base(&existing.url, &refreshed_url);
                        }
                        **request = merged;
                        report.matched += 1;
                    }
                    None => report.added += 1,
                }
            }
            Item::Folder(sub) => merge_folder(sub, existing_requests, report),
        }
    }
}

fn merge_request(existing: &Request, refreshed: Request) -> Request {
    let mut merged = refreshed;

    if !looks_generated(existing) && !existing.name.trim().is_empty() {
        merged.name = existing.name.clone();
    }

    merged.url = preferred_url(&existing.url, &merged.url);

    merged.path_params = merge_key_values(existing.path_params.clone(), merged.path_params, false);
    merged.query = merge_key_values(existing.query.clone(), merged.query, false);
    merged.headers = merge_key_values(existing.headers.clone(), merged.headers, true);
    merged.variables = merge_variables(&existing.variables, merged.variables);
    merged.post_response_variables =
        merge_variables(&existing.post_response_variables, merged.post_response_variables);

    if !body_is_empty(&existing.body) {
        merged.body = existing.body.clone();
    }

    if !existing.auth.is_none() {
        merged.auth = existing.auth.clone();
    }

    if existing
        .docs
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
    {
        merged.docs = existing.docs.clone();
    }

    for tag in &existing.tags {
        if !merged.tags.contains(tag) {
            merged.tags.push(tag.clone());
        }
    }

    for (key, value) in &existing.settings {
        merged.settings.insert(key.clone(), value.clone());
    }

    if !existing.scripts.is_empty() {
        let mut scripts = existing.scripts.clone();
        scripts.merge_missing_from(&merged.scripts);
        merged.scripts = scripts;
    }

    if existing.source.is_none() {
        merged.source = None;
    }

    merged.seq = existing.seq.or(merged.seq);
    merged
}

fn looks_generated(request: &Request) -> bool {
    let prefix = format!("{} ", request.method.as_str().to_uppercase());
    request.name.starts_with(&prefix) && request.name.contains('/')
}

fn body_is_empty(body: &Body) -> bool {
    match body {
        Body::None => true,
        Body::Raw { content, .. } => content.trim().is_empty(),
        _ => false,
    }
}

fn merge_key_values(
    existing: Vec<KeyValue>,
    refreshed: Vec<KeyValue>,
    case_insensitive: bool,
) -> Vec<KeyValue> {
    let mut merged = existing;
    for entry in refreshed {
        let current = merged.iter_mut().find(|current| {
            if case_insensitive {
                current.name.eq_ignore_ascii_case(&entry.name)
            } else {
                current.name == entry.name
            }
        });
        match current {
            Some(current) => {
                if current.value.trim().is_empty() && !entry.value.trim().is_empty() {
                    current.value = entry.value;
                }
                if current.description.is_none() {
                    current.description = entry.description;
                }
            }
            None => merged.push(entry),
        }
    }
    merged
}

fn merge_variables(existing: &[Variable], refreshed: Vec<Variable>) -> Vec<Variable> {
    let mut merged = refreshed;
    for variable in existing {
        match merged.iter_mut().find(|current| current.name == variable.name) {
            Some(current) => {
                if current.value.trim().is_empty() && !variable.value.trim().is_empty() {
                    current.value = variable.value.clone();
                }
                current.enabled = variable.enabled;
                current.secret = variable.secret;
            }
            None => merged.push(variable.clone()),
        }
    }
    merged
}

#[cfg(test)]
#[path = "collection_merge_tests.rs"]
mod tests;
