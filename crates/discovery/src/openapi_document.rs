use cottonapi_core::{Body, RawLanguage};
use serde_json::Value;

use crate::util::join_url;

pub fn document_base(document: &Value, is_swagger_two: bool, repo_base: Option<&str>) -> String {
    if is_swagger_two {
        return swagger_two_base(document, repo_base);
    }

    let server_url = document
        .get("servers")
        .and_then(Value::as_array)
        .and_then(|servers| servers.first())
        .and_then(|server| server.get("url"))
        .and_then(Value::as_str);
    match server_url {
        Some(url) => {
            let expanded = expand_server_variables(url, document);
            if expanded.starts_with('/') {
                join_url(repo_base, &expanded)
            } else {
                expanded.trim_end_matches('/').to_string()
            }
        }
        None => repo_base
            .unwrap_or_default()
            .trim_end_matches('/')
            .to_string(),
    }
}

fn swagger_two_base(document: &Value, repo_base: Option<&str>) -> String {
    let base_path = document
        .get("basePath")
        .and_then(Value::as_str)
        .unwrap_or("");
    let host = document
        .get("host")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty());
    if let Some(host) = host {
        let scheme = document
            .get("schemes")
            .and_then(Value::as_array)
            .and_then(|schemes| schemes.first())
            .and_then(Value::as_str)
            .unwrap_or("http");
        return format!("{}://{}{}", scheme, host.trim_end_matches('/'), base_path)
            .trim_end_matches('/')
            .to_string();
    }
    join_url(repo_base, base_path)
}

fn expand_server_variables(url: &str, document: &Value) -> String {
    let Some(variables) = document
        .get("servers")
        .and_then(Value::as_array)
        .and_then(|servers| servers.first())
        .and_then(|server| server.get("variables"))
        .and_then(Value::as_object)
    else {
        return url.to_string();
    };

    let mut expanded = url.to_string();
    for (name, definition) in variables {
        let default = definition
            .get("default")
            .and_then(Value::as_str)
            .unwrap_or_default();
        expanded = expanded.replace(&format!("{{{name}}}"), default);
    }
    expanded
}

pub fn example_from_content(content: &Value, document: &Value) -> Option<Body> {
    let content = content.as_object()?;
    for (content_type, media) in content {
        if let Some(example) = media.get("example") {
            return Some(content_body(example, content_type));
        }
        if let Some(example) = media
            .get("examples")
            .and_then(Value::as_object)
            .and_then(|examples| examples.values().next())
            .and_then(|example| example.get("value"))
        {
            return Some(content_body(example, content_type));
        }
        if let Some(schema) = media.get("schema") {
            let value = schema_value(schema, document);
            return Some(content_body(&value, content_type));
        }
    }
    None
}

pub fn schema_value(schema: &Value, document: &Value) -> Value {
    let mut seen = Vec::new();
    schema_value_at(schema, document, &mut seen, 0)
}

fn content_body(value: &Value, content_type: &str) -> Body {
    let body = json_body(value);
    if content_type.contains("json") {
        return body;
    }
    match body {
        Body::Raw { content, .. } => Body::raw(RawLanguage::Text, content),
        other => other,
    }
}

fn schema_value_at(
    schema: &Value,
    document: &Value,
    seen: &mut Vec<String>,
    depth: usize,
) -> Value {
    if depth > 12 {
        return Value::Object(serde_json::Map::new());
    }
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        if seen.iter().any(|value| value == reference) {
            return Value::Object(serde_json::Map::new());
        }
        let Some(target) = resolve_reference(document, reference) else {
            return Value::Object(serde_json::Map::new());
        };
        seen.push(reference.to_string());
        let value = schema_value_at(target, document, seen, depth + 1);
        seen.pop();
        return value;
    }
    if let Some(example) = schema.get("example") {
        return example.clone();
    }
    if let Some(default) = schema.get("default") {
        return default.clone();
    }
    if let Some(value) = schema
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|values| values.first())
    {
        return value.clone();
    }
    for combinator in ["allOf", "oneOf", "anyOf"] {
        if let Some(items) = schema.get(combinator).and_then(Value::as_array) {
            let mut object = serde_json::Map::new();
            for item in items {
                let value = schema_value_at(item, document, seen, depth + 1);
                if let Value::Object(fields) = value {
                    object.extend(fields);
                }
            }
            if !object.is_empty() {
                return Value::Object(object);
            }
            if let Some(first) = items.first() {
                return schema_value_at(first, document, seen, depth + 1);
            }
        }
    }

    match schema.get("type").and_then(Value::as_str) {
        Some("object") | None if schema.get("properties").is_some() => {
            let mut object = serde_json::Map::new();
            if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
                for (name, property) in properties {
                    object.insert(
                        name.clone(),
                        schema_value_at(property, document, seen, depth + 1),
                    );
                }
            }
            Value::Object(object)
        }
        Some("array") => {
            let Some(items) = schema.get("items") else {
                return Value::Array(Vec::new());
            };
            let item = schema_value_at(items, document, seen, depth + 1);
            if item.is_object() {
                Value::Array(vec![item])
            } else {
                Value::Array(Vec::new())
            }
        }
        Some("integer") | Some("number") => Value::Number(0.into()),
        Some("boolean") => Value::Bool(false),
        Some("string") => Value::String(String::new()),
        _ => Value::Object(serde_json::Map::new()),
    }
}

fn resolve_reference<'a>(document: &'a Value, reference: &str) -> Option<&'a Value> {
    let pointer = reference.strip_prefix('#')?;
    document.pointer(pointer)
}

pub fn json_body(value: &Value) -> Body {
    match value {
        Value::String(text) => Body::raw(RawLanguage::Json, text.clone()),
        other => Body::raw(
            RawLanguage::Json,
            serde_json::to_string_pretty(other).unwrap_or_else(|_| other.to_string()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::document_base;
    use serde_json::json;

    #[test]
    fn builds_swagger_two_base_from_host_and_base_path() {
        let document = json!({
            "swagger": "2.0",
            "host": "api.example.com",
            "basePath": "/v1",
            "schemes": ["https"]
        });
        assert_eq!(
            document_base(&document, true, None),
            "https://api.example.com/v1"
        );
    }

    #[test]
    fn resolves_relative_openapi_servers_against_repo_base() {
        let document = json!({"servers": [{"url": "/v2"}]});
        assert_eq!(
            document_base(&document, false, Some("http://localhost:9000")),
            "http://localhost:9000/v2"
        );
    }
}
