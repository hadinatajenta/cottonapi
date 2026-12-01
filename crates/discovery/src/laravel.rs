use cottonapi_core::Request;
use std::fs;
use std::path::Path;

use crate::comments::{strip, CommentSyntax};
use crate::laravel_groups::{group_prefix, match_declaration, read_word, skip_whitespace};
use crate::util::{join_segments, join_url, read_string_literal, request};

const ROUTE_METHODS: &[&str] = &[
    "get",
    "post",
    "put",
    "patch",
    "delete",
    "options",
    "any",
    "match",
    "resource",
    "apiResource",
];

pub fn extract(
    path: &Path,
    relative: &str,
    repo_base: Option<&str>,
) -> (Vec<Request>, Vec<String>) {
    let mut warnings = Vec::new();
    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            warnings.push(format!("{relative}: cannot read file: {error}"));
            return (Vec::new(), warnings);
        }
    };

    let stripped = strip(&source, CommentSyntax::php());
    let chars: Vec<char> = stripped.chars().collect();
    let mut parser = Parser {
        chars,
        index: 0,
        depth: 0,
        groups: Vec::new(),
        pending_prefix: None,
        requests: Vec::new(),
        warnings: Vec::new(),
        source: relative.to_string(),
        base_url: repo_base.map(str::to_string),
    };
    parser.run();
    warnings.append(&mut parser.warnings);
    (parser.requests, warnings)
}

struct Parser {
    chars: Vec<char>,
    index: usize,
    depth: usize,
    groups: Vec<(usize, String)>,
    pending_prefix: Option<String>,
    requests: Vec<Request>,
    warnings: Vec<String>,
    source: String,
    base_url: Option<String>,
}

impl Parser {
    fn run(&mut self) {
        while self.index < self.chars.len() {
            let current = self.chars[self.index];

            if current == '\'' || current == '"' {
                if let Some((_, end)) = read_string_literal(&self.chars, self.index) {
                    self.index = end;
                    continue;
                }
            }

            if current == '{' {
                self.depth += 1;
                if let Some(prefix) = self.pending_prefix.take() {
                    self.groups.push((self.depth, prefix));
                }
                self.index += 1;
                continue;
            }

            if current == '}' {
                if self
                    .groups
                    .last()
                    .is_some_and(|(group_depth, _)| *group_depth == self.depth)
                {
                    self.groups.pop();
                }
                self.depth = self.depth.saturating_sub(1);
                self.index += 1;
                continue;
            }

            if self.starts_with("->group") && self.group_keyword_boundary() {
                if let Some(open) = self.find_open_paren(self.index + "->group".len()) {
                    let prefix = group_prefix(&self.chars, self.index, open);
                    self.pending_prefix = Some(prefix);
                    self.index = open + 1;
                    continue;
                }
            }

            if self.starts_with("Route::group") && self.previous_is_not_identifier() {
                let after = self.index + "Route::group".len();
                let after = skip_whitespace(&self.chars, after);
                if self.chars.get(after) == Some(&'(') {
                    let prefix = group_prefix(&self.chars, self.index, after);
                    self.pending_prefix = Some(prefix);
                    self.index = after + 1;
                    continue;
                }
            }

            if self.starts_with("Route::") && self.previous_is_not_identifier() {
                let after = self.index + "Route::".len();
                let (method, method_end) = read_word(&self.chars, after);
                if ROUTE_METHODS.contains(&method.as_str()) {
                    if let Some(open) = self.find_open_paren(method_end) {
                        self.handle_route(&method, open);
                        self.index = open + 1;
                        continue;
                    }
                }
            }

            if current == '$' {
                if let Some(handle) = self.parse_instance_call() {
                    self.index = handle;
                    continue;
                }
            }

            self.index += 1;
        }
    }

    fn parse_instance_call(&mut self) -> Option<usize> {
        let (variable, variable_end) = read_word(&self.chars, self.index + 1);
        if variable.is_empty() {
            return None;
        }
        let mut cursor = skip_whitespace(&self.chars, variable_end);
        if !self.chars[cursor..].starts_with(&['-', '>']) {
            return None;
        }
        cursor = skip_whitespace(&self.chars, cursor + 2);
        let (method, method_end) = read_word(&self.chars, cursor);
        if !ROUTE_METHODS.contains(&method.as_str()) {
            return None;
        }
        let open = self.find_open_paren(method_end)?;
        self.handle_route(&method, open);
        Some(open + 1)
    }

    fn handle_route(&mut self, method: &str, open: usize) {
        let prefix = self.current_prefix();
        let built = match method {
            "match" => self.parse_match(&prefix),
            "resource" | "apiResource" => self.parse_resource(&prefix),
            "any" => self
                .path_at(open)
                .map(|route_path| vec![self.build("ANY", &prefix, &route_path)]),
            _ => self.path_at(open).map(|route_path| {
                vec![self.build(&method.to_ascii_uppercase(), &prefix, &route_path)]
            }),
        };
        if let Some(requests) = built {
            self.requests.extend(requests);
        } else {
            self.warnings
                .push(format!("unparseable `{method}` route declaration"));
        }
    }

    fn parse_match(&self, prefix: &str) -> Option<Vec<Request>> {
        let open = self.open_for_index()?;
        let (methods, route_path) = match_declaration(&self.chars, open)?;
        Some(
            methods
                .into_iter()
                .map(|method| self.build(&method.to_ascii_uppercase(), prefix, &route_path))
                .collect(),
        )
    }

    fn parse_resource(&self, prefix: &str) -> Option<Vec<Request>> {
        let open = self.open_for_index()?;
        let resource_path = self.parse_path_from(open + 1)?;
        let base = join_segments(&[prefix, &resource_path]);
        let item = format!("{}/{{id}}", base.trim_end_matches('/'));
        Some(vec![
            self.build("GET", "", &base),
            self.build("POST", "", &base),
            self.build("GET", "", &item),
            self.build("PUT", "", &item),
            self.build("DELETE", "", &item),
        ])
    }

    fn build(&self, method: &str, prefix: &str, route_path: &str) -> Request {
        let path = if route_path.starts_with("http://") || route_path.starts_with("https://") {
            route_path.to_string()
        } else {
            join_segments(&[prefix, route_path])
        };
        let url = if route_path.starts_with("http") {
            path.clone()
        } else {
            join_url(self.base_url.as_deref(), &path)
        };
        let name = format!("{method} {path}");
        request(method, url, name, Some(self.source.as_str()))
    }

    fn path_at(&self, open: usize) -> Option<String> {
        self.parse_path_from(open + 1)
    }

    fn parse_path_from(&self, from: usize) -> Option<String> {
        let cursor = skip_whitespace(&self.chars, from);
        let (value, _) = read_string_literal(&self.chars, cursor)?;
        Some(value)
    }

    fn current_prefix(&self) -> String {
        let parts: Vec<&str> = self
            .groups
            .iter()
            .map(|(_, value)| value.as_str())
            .collect();
        join_segments(&parts)
    }

    fn open_for_index(&self) -> Option<usize> {
        let mut cursor = self.index;
        while cursor < self.chars.len() && self.chars[cursor] != '(' {
            cursor += 1;
        }
        (cursor < self.chars.len()).then_some(cursor)
    }

    fn find_open_paren(&self, from: usize) -> Option<usize> {
        let mut cursor = from;
        while cursor < self.chars.len() {
            match self.chars[cursor] {
                '(' => return Some(cursor),
                ';' | '{' | '}' => return None,
                _ => cursor += 1,
            }
        }
        None
    }

    fn starts_with(&self, needle: &str) -> bool {
        let needle: Vec<char> = needle.chars().collect();
        self.chars[self.index..].starts_with(&needle)
    }

    fn previous_is_not_identifier(&self) -> bool {
        self.index == 0
            || !(self.chars[self.index - 1].is_ascii_alphanumeric()
                || self.chars[self.index - 1] == '_')
    }

    fn group_keyword_boundary(&self) -> bool {
        let after = self.index + "->group".len();
        self.chars
            .get(after)
            .is_none_or(|character| !(character.is_ascii_alphanumeric() || *character == '_'))
    }
}

#[cfg(test)]
#[path = "laravel_tests.rs"]
mod tests;
