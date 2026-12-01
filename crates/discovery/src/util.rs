use cottonapi_core::{Body, KeyValue, Method, Protocol, Request, Variable};

pub fn is_http_url(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub fn ensure_leading_slash(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        "/".to_string()
    } else if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    }
}

pub fn join_segments(parts: &[&str]) -> String {
    let mut joined = String::new();
    for part in parts {
        let trimmed = part.trim();
        if trimmed.is_empty() || trimmed == "/" {
            continue;
        }
        joined.push('/');
        joined.push_str(trimmed.trim_matches('/'));
    }
    if joined.is_empty() {
        "/".to_string()
    } else {
        joined
    }
}

pub fn join_url(base: Option<&str>, path: &str) -> String {
    let trimmed = path.trim();
    if is_http_url(trimmed) {
        return trimmed.to_string();
    }
    match base.map(str::trim).filter(|value| !value.is_empty()) {
        Some(base) if is_http_url(base) => {
            format!(
                "{}{}",
                base.trim_end_matches('/'),
                ensure_leading_slash(trimmed)
            )
        }
        Some(base) => join_segments(&[base, trimmed]),
        None => ensure_leading_slash(trimmed),
    }
}

pub fn path_parameters(path: &str) -> Vec<KeyValue> {
    let chars: Vec<char> = path.chars().collect();
    let mut names: Vec<String> = Vec::new();
    let mut index = 0;

    while index < chars.len() {
        let current = chars[index];
        if current == '{' && chars.get(index + 1) == Some(&'{') {
            let mut end = index + 2;
            while end + 1 < chars.len() {
                if chars[end] == '}' && chars[end + 1] == '}' {
                    end += 2;
                    break;
                }
                end += 1;
            }
            index = end;
            continue;
        }
        if current == '{' && chars.get(index + 1) != Some(&'{') {
            if let Some(end) = find_char(&chars, index + 1, '}') {
                let name: String = chars[index + 1..end].iter().collect();
                let cleaned = name
                    .trim()
                    .trim_end_matches('?')
                    .trim_start_matches('*')
                    .trim_end_matches('*')
                    .to_string();
                if is_parameter_name(&cleaned) && !names.contains(&cleaned) {
                    names.push(cleaned);
                }
                index = end + 1;
                continue;
            }
        }

        if current == ':' {
            let previous = index.checked_sub(1).and_then(|pos| chars.get(pos));
            let is_relative_start = index == 0 || previous == Some(&'/');
            if is_relative_start {
                let mut end = index + 1;
                while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_')
                {
                    end += 1;
                }
                if end > index + 1 {
                    let name: String = chars[index + 1..end].iter().collect();
                    if !names.contains(&name) {
                        names.push(name);
                    }
                    index = end;
                    continue;
                }
            }
        }

        index += 1;
    }

    names
        .into_iter()
        .map(|name| KeyValue::new(name, ""))
        .collect()
}

fn is_parameter_name(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

pub fn find_char(chars: &[char], from: usize, needle: char) -> Option<usize> {
    let mut index = from;
    while index < chars.len() {
        if chars[index] == needle {
            return Some(index);
        }
        index += 1;
    }
    None
}

pub fn read_string_literal(chars: &[char], position: usize) -> Option<(String, usize)> {
    let quote = *chars.get(position)?;
    if quote != '\'' && quote != '"' && quote != '`' {
        return None;
    }

    let mut value = String::new();
    let mut index = position + 1;
    while index < chars.len() {
        let current = chars[index];
        if current == '\\' {
            if let Some(escaped) = chars.get(index + 1) {
                value.push(*escaped);
                index += 2;
                continue;
            }
        }
        if current == quote {
            return Some((value, index + 1));
        }
        value.push(current);
        index += 1;
    }
    None
}

pub fn literal_in_expression(expression: &str) -> Option<String> {
    let chars: Vec<char> = expression.chars().collect();
    let mut literals = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '\'' || chars[index] == '"' || chars[index] == '`' {
            if let Some((value, end)) = read_string_literal(&chars, index) {
                literals.push(value);
                index = end;
                continue;
            }
        }
        index += 1;
    }
    literals.pop()
}

pub fn request(method: &str, url: String, name: String, source: Option<&str>) -> Request {
    let mut request = Request::new(name, Method::new(method), url.clone());
    request.path_params = path_parameters(url.as_str());
    if let Some(source) = source {
        request.source = Some(source.to_string());
    }
    request
}

pub fn sort_requests(requests: &mut [Request]) {
    requests.sort_by(|left, right| {
        left.url
            .cmp(&right.url)
            .then_with(|| left.method.as_str().cmp(right.method.as_str()))
            .then_with(|| left.name.cmp(&right.name))
    });
}

pub fn merge_duplicate_requests(requests: &mut Vec<Request>) -> usize {
    let before = requests.len();
    let mut merged: Vec<Request> = Vec::with_capacity(before);
    let mut positions: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();

    for request in requests.drain(..) {
        let key = crate::grouping::request_identity(request.method.as_str(), &request.url);
        match positions.get(&key).copied() {
            Some(index) => merge_request_into(&mut merged[index], request),
            None => {
                positions.insert(key, merged.len());
                merged.push(request);
            }
        }
    }

    let removed = before - merged.len();
    *requests = merged;
    removed
}

fn merge_request_into(target: &mut Request, source: Request) {
    if target.name.trim().is_empty()
        || (looks_generated_name(target) && !looks_generated_name(&source))
    {
        target.name = source.name;
    }

    if url_score(&source.url) > url_score(&target.url) {
        target.url = source.url;
    }

    merge_entries(&mut target.path_params, source.path_params, false);
    merge_entries(&mut target.query, source.query, false);
    merge_entries(&mut target.headers, source.headers, true);
    merge_variables(&mut target.variables, source.variables);
    merge_variables(
        &mut target.post_response_variables,
        source.post_response_variables,
    );

    if body_is_empty(&target.body) && !body_is_empty(&source.body) {
        target.body = source.body;
    }

    if target.auth.is_none() && !source.auth.is_none() {
        target.auth = source.auth;
    }

    if target.docs.as_deref().is_none_or(|value| value.trim().is_empty()) {
        target.docs = source.docs;
    }

    for tag in source.tags {
        if !target.tags.contains(&tag) {
            target.tags.push(tag);
        }
    }

    for (key, value) in source.settings {
        target.settings.entry(key).or_insert(value);
    }

    target.scripts.merge_missing_from(&source.scripts);

    for assertion in source.assertions {
        if !target
            .assertions
            .iter()
            .any(|current| current.expression == assertion.expression)
        {
            target.assertions.push(assertion);
        }
    }

    if target.source.is_none() {
        target.source = source.source;
    }
    target.seq = target.seq.or(source.seq);

    if target.protocol == Protocol::default() && source.protocol != Protocol::default() {
        target.protocol = source.protocol;
    }
}

fn looks_generated_name(request: &Request) -> bool {
    let prefix = format!("{} ", request.method.as_str().to_uppercase());
    request.name.starts_with(&prefix) && request.name.contains('/')
}

fn url_score(url: &str) -> u8 {
    if url.contains("{{") {
        3
    } else if url.starts_with("http://") || url.starts_with("https://") {
        2
    } else {
        1
    }
}

fn body_is_empty(body: &Body) -> bool {
    match body {
        Body::None => true,
        Body::Raw { content, .. } => content.trim().is_empty(),
        _ => false,
    }
}

fn merge_entries(target: &mut Vec<KeyValue>, source: Vec<KeyValue>, case_insensitive: bool) {
    for entry in source {
        let current = target.iter_mut().find(|current| {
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
            None => target.push(entry),
        }
    }
}

fn merge_variables(target: &mut Vec<Variable>, source: Vec<Variable>) {
    for variable in source {
        if !target.iter().any(|current| current.name == variable.name) {
            target.push(variable);
        }
    }
}

pub fn strip_dot_segments(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            value => segments.push(value),
        }
    }
    if path.starts_with('/') {
        format!("/{}", segments.join("/"))
    } else {
        segments.join("/")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ensure_leading_slash, join_segments, join_url, merge_duplicate_requests, path_parameters,
        strip_dot_segments,
    };
    use cottonapi_core::{Body, KeyValue, Method, RawLanguage, Request};

    #[test]
    fn joins_base_and_relative_path() {
        assert_eq!(
            join_url(Some("http://localhost:8080/"), "/v1/users"),
            "http://localhost:8080/v1/users"
        );
        assert_eq!(join_url(None, "v1/users"), "/v1/users");
        assert_eq!(join_url(Some("http://x"), "https://y/z"), "https://y/z");
    }

    #[test]
    fn joins_segments_without_double_slashes() {
        assert_eq!(join_segments(&["/v1/", "/users", ""]), "/v1/users");
        assert_eq!(ensure_leading_slash("users"), "/users");
        assert_eq!(ensure_leading_slash(""), "/");
    }

    #[test]
    fn extracts_braced_and_colon_parameters() {
        let params = path_parameters("/v1/users/{user_id}/items/:itemId/{flag?}");
        let names: Vec<&str> = params.iter().map(|value| value.name.as_str()).collect();
        assert_eq!(names, vec!["user_id", "itemId", "flag"]);
    }

    #[test]
    fn keeps_handlebars_template_untouched() {
        let params = path_parameters("/v1/{{base}}/users/{id}");
        let names: Vec<&str> = params.iter().map(|value| value.name.as_str()).collect();
        assert_eq!(names, vec!["id"]);
    }

    #[test]
    fn merges_duplicate_method_path_pairs_and_fills_fields() {
        let mut request = Request::new("GET /api/v1/users", Method::new("GET"), "/api/v1/users");
        request.query.push(KeyValue::new("page", "1"));

        let mut richer =
            Request::new("List users", Method::new("GET"), "{{base}}/api/v1/users");
        richer.headers.push(KeyValue::new("X-Request-ID", ""));
        richer.query.push(KeyValue::new("limit", ""));
        richer.body = Body::raw(RawLanguage::Json, "{\"ok\":true}");

        let mut requests = vec![
            request,
            richer,
            Request::new("POST /api/v1/users", Method::new("POST"), "/api/v1/users"),
        ];
        assert_eq!(merge_duplicate_requests(&mut requests), 1);
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].name, "List users");
        assert_eq!(requests[0].url, "{{base}}/api/v1/users");
        assert_eq!(requests[0].headers.len(), 1);
        assert_eq!(requests[0].query.len(), 2);
        assert!(!requests[0].body.is_empty());
    }

    #[test]
    fn normalizes_dot_segments() {
        assert_eq!(strip_dot_segments("./routes/../user"), "user");
        assert_eq!(strip_dot_segments("/a/./b/../c"), "/a/c");
    }
}
