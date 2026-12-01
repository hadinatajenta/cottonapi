use cottonapi_core::{KeyValue, Request};
use serde_json::Value;
use std::fs;
use std::path::Path;

use crate::openapi_document::{document_base, example_from_content, json_body, schema_value};
use crate::util::{join_url, path_parameters, request};

const HTTP_METHODS: &[&str] = &[
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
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

    let document = if path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
    {
        serde_json::from_str::<Value>(&source).map_err(|error| error.to_string())
    } else {
        serde_yaml::from_str::<Value>(&source).map_err(|error| error.to_string())
    };

    let document = match document {
        Ok(document) => document,
        Err(error) => {
            warnings.push(format!("{relative}: invalid API document: {error}"));
            return (Vec::new(), warnings);
        }
    };

    let is_swagger_two = document.get("swagger").and_then(Value::as_str).is_some();
    let is_openapi_three = document.get("openapi").and_then(Value::as_str).is_some();
    if !is_swagger_two && !is_openapi_three {
        warnings.push(format!(
            "{relative}: file name suggests an API document but no swagger/openapi version is declared"
        ));
        return (Vec::new(), warnings);
    }

    let base = document_base(&document, is_swagger_two, repo_base);
    let Some(paths) = document.get("paths").and_then(Value::as_object) else {
        warnings.push(format!("{relative}: document has no paths object"));
        return (Vec::new(), warnings);
    };

    let mut requests = Vec::new();
    for (route_path, item) in paths {
        let Some(item) = item.as_object() else {
            continue;
        };
        if item.contains_key("$ref") {
            warnings.push(format!(
                "{relative}: skipped referenced path item `{route_path}`"
            ));
            continue;
        }

        let shared_parameters = item
            .get("parameters")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        for method in HTTP_METHODS {
            let Some(operation) = item.get(*method).and_then(Value::as_object) else {
                continue;
            };
            let built = build_request(
                method,
                route_path,
                operation,
                &shared_parameters,
                &base,
                relative,
                &document,
            );
            requests.push(built);
        }
    }

    (requests, warnings)
}

fn build_request(
    method: &str,
    route_path: &str,
    operation: &serde_json::Map<String, Value>,
    shared_parameters: &[Value],
    base: &str,
    relative: &str,
    document: &Value,
) -> Request {
    let upper_method = method.to_ascii_uppercase();
    let url = join_url(Some(base), route_path);
    let name = operation_name(operation, &upper_method, route_path);

    let mut built = request(&upper_method, url.clone(), name, Some(relative));
    let mut path_descriptions = Vec::new();
    let mut parameters = shared_parameters.to_vec();
    if let Some(own) = operation.get("parameters").and_then(Value::as_array) {
        parameters.extend(own.iter().cloned());
    }

    for parameter in &parameters {
        let Some(parameter) = parameter.as_object() else {
            continue;
        };
        let Some(location) = parameter.get("in").and_then(Value::as_str) else {
            continue;
        };
        let Some(name) = parameter.get("name").and_then(Value::as_str) else {
            continue;
        };
        let description = parameter
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_string);
        let required = parameter
            .get("required")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        match location {
            "path" => path_descriptions.push((name.to_string(), description)),
            "query" => {
                let mut entry = KeyValue::new(name, parameter_value(parameter, document));
                entry.description = description;
                built.query.push(entry);
            }
            "header" => {
                let mut entry = KeyValue::new(name, parameter_value(parameter, document));
                entry.description = description;
                built.headers.push(entry);
            }
            "body" => {
                if let Some(schema) = parameter.get("schema") {
                    built.body = json_body(&schema_value(schema, document));
                }
            }
            _ => {
                if !required {
                    continue;
                }
            }
        }
    }

    for path_parameter in path_parameters(&url) {
        let description = path_descriptions
            .iter()
            .find(|(name, _)| name == &path_parameter.name)
            .and_then(|(_, description)| description.clone());
        built.path_params.push(KeyValue {
            name: path_parameter.name,
            value: String::new(),
            enabled: true,
            description,
        });
    }

    built.docs = operation
        .get("description")
        .and_then(Value::as_str)
        .map(str::to_string);
    built.tags = operation
        .get("tags")
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    if built.body.is_empty() {
        if let Some(content) = operation
            .get("requestBody")
            .and_then(|body| body.get("content"))
        {
            if let Some(example) = example_from_content(content, document) {
                built.body = example;
            }
            if let Some(content_type) = content
                .as_object()
                .and_then(|content| content.keys().next())
            {
                if content_type.contains("json") {
                    push_header(&mut built, "Content-Type", content_type);
                }
            }
        }
    }

    if let Some(content_types) = operation.get("consumes").and_then(Value::as_array) {
        if let Some(content_type) = content_types.first().and_then(Value::as_str) {
            push_header(&mut built, "Content-Type", content_type);
        }
    }
    if let Some(content_types) = operation.get("produces").and_then(Value::as_array) {
        if let Some(content_type) = content_types.first().and_then(Value::as_str) {
            push_header(&mut built, "Accept", content_type);
        }
    }

    built
}

fn parameter_value(
    parameter: &serde_json::Map<String, Value>,
    document: &Value,
) -> String {
    if let Some(value) = parameter.get("example") {
        return scalar_value(value);
    }
    if let Some(value) = parameter.get("default") {
        return scalar_value(value);
    }
    if let Some(schema) = parameter.get("schema") {
        let value = schema_value(schema, document);
        return scalar_value(&value);
    }
    String::new()
}

fn scalar_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn push_header(request: &mut Request, name: &str, value: &str) {
    if request
        .headers
        .iter()
        .any(|header| header.name.eq_ignore_ascii_case(name))
    {
        return;
    }
    request.headers.push(KeyValue::new(name, value));
}

fn operation_name(
    operation: &serde_json::Map<String, Value>,
    method: &str,
    route_path: &str,
) -> String {
    if let Some(summary) = operation.get("summary").and_then(Value::as_str) {
        let trimmed = summary.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(operation_id) = operation.get("operationId").and_then(Value::as_str) {
        let trimmed = operation_id.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    format!("{method} {route_path}")
}

#[cfg(test)]
#[path = "openapi_tests.rs"]
mod tests;
