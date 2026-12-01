use cottonapi_core::{Body, KeyValue, RawLanguage, Request};
use std::fs;
use std::path::Path;

use crate::util::{join_url, request};

struct Section<'a> {
    name: String,
    lines: Vec<&'a str>,
}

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

    let mut requests = Vec::new();
    for section in split_sections(&source) {
        match parse_section(&section, repo_base, relative) {
            Ok(Some(parsed)) => requests.push(parsed),
            Ok(None) => {}
            Err(message) => warnings.push(format!("{relative}: {message}")),
        }
    }
    (requests, warnings)
}

fn split_sections(source: &str) -> Vec<Section<'_>> {
    let mut sections: Vec<Section<'_>> = Vec::new();
    let mut current = Section {
        name: String::new(),
        lines: Vec::new(),
    };

    for line in source.lines() {
        let line = line.trim_end_matches('\r');
        let trimmed = line.trim_start();
        if trimmed.starts_with("###") {
            if !current.lines.is_empty() || !current.name.is_empty() {
                sections.push(current);
            }
            current = Section {
                name: trimmed.trim_start_matches('#').trim().to_string(),
                lines: Vec::new(),
            };
            continue;
        }
        current.lines.push(line);
    }

    if !current.lines.is_empty() || !current.name.is_empty() {
        sections.push(current);
    }
    sections
}

fn parse_section(
    section: &Section<'_>,
    repo_base: Option<&str>,
    relative: &str,
) -> Result<Option<Request>, String> {
    let mut index = 0;
    let mut request_line = None;
    while index < section.lines.len() {
        let trimmed = section.lines[index].trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            index += 1;
            continue;
        }
        request_line = Some((trimmed.to_string(), index));
        break;
    }

    let Some((line, line_index)) = request_line else {
        return Ok(None);
    };
    if !looks_like_request_line(&line) {
        return Ok(None);
    }
    let (method, raw_url) = split_request_line(&line)?;
    let url = resolve_url(raw_url, repo_base);
    let name = if section.name.is_empty() {
        format!("{method} {url}")
    } else {
        section.name.clone()
    };

    let mut parsed = request(&method, url, name, Some(relative));
    let mut cursor = line_index + 1;
    while cursor < section.lines.len() {
        let line = section.lines[cursor].trim();
        if line.is_empty() {
            cursor += 1;
            break;
        }
        if line.starts_with('#') || line.starts_with("//") {
            cursor += 1;
            continue;
        }
        if let Some((header_name, value)) = line.split_once(':') {
            parsed
                .headers
                .push(KeyValue::new(header_name.trim(), value.trim()));
        }
        cursor += 1;
    }

    let body: String = section.lines[cursor..].join("\n").trim_end().to_string();
    if !body.is_empty() {
        parsed.body = Body::raw(body_language(&parsed.headers), body);
    }
    Ok(Some(parsed))
}

fn looks_like_request_line(line: &str) -> bool {
    let Some(method) = line.split_whitespace().next() else {
        return false;
    };
    method.len() >= 2
        && method
            .chars()
            .all(|character| character.is_ascii_uppercase())
}

fn split_request_line(line: &str) -> Result<(String, &str), String> {
    let mut parts = line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| "empty request line".to_string())?;
    if !method
        .chars()
        .all(|character| character.is_ascii_alphabetic())
    {
        return Err(format!("expected an HTTP method, found `{method}`"));
    }
    let url = parts
        .next()
        .ok_or_else(|| format!("request line `{line}` is missing a URL"))?;
    Ok((method.to_ascii_uppercase(), url))
}

fn resolve_url(url: &str, repo_base: Option<&str>) -> String {
    if url.contains("://") || url.starts_with("{{") {
        return url.to_string();
    }
    join_url(repo_base, url)
}

fn body_language(headers: &[KeyValue]) -> RawLanguage {
    let content_type = headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case("content-type"))
        .map(|header| header.value.to_ascii_lowercase())
        .unwrap_or_default();

    if content_type.contains("json") {
        RawLanguage::Json
    } else if content_type.contains("xml") {
        RawLanguage::Xml
    } else if content_type.contains("html") {
        RawLanguage::Html
    } else {
        RawLanguage::Text
    }
}

#[cfg(test)]
mod tests {
    use super::extract;
    use cottonapi_core::{Body, RawLanguage};
    use std::fs;
    use std::path::PathBuf;

    fn workspace(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cottonapi-discovery-http-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn parses_named_requests_headers_and_bodies() {
        let dir = workspace("basic");
        let path = dir.join("manual.http");
        fs::write(
            &path,
            "### Register\nPOST /api/users\nContent-Type: application/json\nAuthorization: {{token}}\n\n{\"name\":\"Joko\"}\n\n### Current user\nGET /api/users/{{userId}}\nAccept: application/json\n",
        )
        .expect("write");

        let (requests, warnings) = extract(&path, "manual.http", Some("http://localhost:3000"));
        assert!(warnings.is_empty());
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].name, "Register");
        assert_eq!(requests[0].url, "http://localhost:3000/api/users");
        assert_eq!(requests[0].headers[1].value, "{{token}}");
        assert!(matches!(
            &requests[0].body,
            Body::Raw {
                language: RawLanguage::Json,
                content
            } if content.contains("Joko")
        ));
        assert_eq!(requests[1].name, "Current user");
        assert_eq!(
            requests[1].url,
            "http://localhost:3000/api/users/{{userId}}"
        );
    }

    #[test]
    fn keeps_absolute_urls_and_defaults_names() {
        let dir = workspace("absolute");
        let path = dir.join("a.rest");
        fs::write(&path, "GET https://api.example.com/v1/ping\n").expect("write");
        let (requests, _) = extract(&path, "a.rest", Some("http://ignored"));
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url, "https://api.example.com/v1/ping");
        assert_eq!(requests[0].name, "GET https://api.example.com/v1/ping");
    }

    #[test]
    fn ignores_variable_declaration_sections() {
        let dir = workspace("variables");
        let path = dir.join("vars.http");
        fs::write(
            &path,
            "@baseUrl = http://localhost\n###\nGET {{baseUrl}}/ping\n",
        )
        .expect("write");
        let (requests, warnings) = extract(&path, "vars.http", None);
        assert!(warnings.is_empty());
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url, "{{baseUrl}}/ping");
    }
}
