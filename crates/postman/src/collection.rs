use crate::auth::map_auth;
use crate::body::map_body;
use crate::schema::{
    scalar_to_string, script_source, Event, Header, Item as PostmanItem, PostmanCollection,
    PostmanEnvironment, RequestField, Script, UrlField, Variable as PostmanVariable,
};
use crate::url::parse_url;
use cottonapi_core::{
    Body, Collection, Environment, Folder, ImportError, ImportOutput, KeyValue, Method, Protocol,
    Request as CoreRequest, Scripts, Variable,
};
use serde_json::Value;
use std::fs;
use std::path::Path;

pub fn is_postman(value: &Value) -> bool {
    value.get("info").is_some_and(Value::is_object)
        && value.get("item").is_some_and(Value::is_array)
}

pub fn is_environment(value: &Value) -> bool {
    value.get("values").is_some_and(Value::is_array) && value.get("info").is_none()
}

pub fn import_path(path: &Path) -> Result<ImportOutput, ImportError> {
    let source = fs::read_to_string(path).map_err(|error| ImportError::io(path, error))?;
    import_str(&source, path)
}

pub fn import_environment_path(path: &Path) -> Result<Environment, ImportError> {
    let source = fs::read_to_string(path).map_err(|error| ImportError::io(path, error))?;
    import_environment_str(&source, path)
}

pub fn import_environment_str(source: &str, path: &Path) -> Result<Environment, ImportError> {
    let value: Value =
        serde_json::from_str(source).map_err(|error| ImportError::json(path, error))?;

    if !is_environment(&value) {
        return Err(ImportError::unsupported(
            "not a Postman environment file (missing `values`)",
        ));
    }

    let env: PostmanEnvironment =
        serde_json::from_value(value).map_err(|error| ImportError::json(path, error))?;

    let fallback_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("environment")
        .to_string();

    Ok(Environment {
        name: env
            .name
            .filter(|name| !name.is_empty())
            .unwrap_or(fallback_name),
        variables: env.values.iter().map(map_variable).collect(),
    })
}

pub fn import_str(source: &str, path: &Path) -> Result<ImportOutput, ImportError> {
    let value: Value =
        serde_json::from_str(source).map_err(|error| ImportError::json(path, error))?;

    if is_environment(&value) {
        return Err(ImportError::unsupported(
            "Postman environment files are not supported yet; import the collection instead",
        ));
    }

    if !is_postman(&value) {
        return Err(ImportError::unsupported(
            "not a Postman collection v2.x file (missing `info` and `item`)",
        ));
    }

    let source_schema = value
        .get("info")
        .and_then(|info| info.get("schema"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let collection: PostmanCollection =
        serde_json::from_value(value).map_err(|error| ImportError::json(path, error))?;

    let mut output = build_collection(collection);
    if let Some(schema) = source_schema {
        if !schema.contains("/v2.") {
            output.warnings.push(format!(
                "collection schema `{schema}` is not v2.x; imported best effort"
            ));
        }
    }
    Ok(output)
}

fn build_collection(source: PostmanCollection) -> ImportOutput {
    let mut warnings = Vec::new();
    let name = source
        .info
        .name
        .clone()
        .unwrap_or_else(|| "postman".to_string());

    let mut collection = Collection::new(name.clone());
    collection.version = source.info.version.as_ref().and_then(scalar_to_string);
    collection.root.name = name;
    collection.root.auth = map_auth(source.auth.as_ref(), &mut warnings);
    collection.root.variables = source.variable.iter().map(map_variable).collect();

    for item in &source.item {
        if let Some(mapped) = map_item(item, &mut warnings) {
            collection.root.items.push(mapped);
        }
    }

    ImportOutput::with_warnings(collection, warnings)
}

fn map_item(item: &PostmanItem, warnings: &mut Vec<String>) -> Option<cottonapi_core::Item> {
    if let Some(field) = &item.request {
        let request = map_request(item, field, warnings);
        return Some(cottonapi_core::Item::Request(Box::new(request)));
    }

    if !item.item.is_empty() {
        let mut folder = Folder::new(item.name.clone());
        folder.auth = map_auth(item.auth.as_ref(), warnings);
        folder.scripts = map_scripts(&item.event);
        folder.docs = item.description.clone().into_text();
        for child in &item.item {
            if let Some(mapped) = map_item(child, warnings) {
                folder.items.push(mapped);
            }
        }
        return Some(cottonapi_core::Item::Folder(Box::new(folder)));
    }

    if !item.name.is_empty() {
        warnings.push(format!(
            "item `{}` has neither request nor children",
            item.name
        ));
    }
    None
}

fn map_request(
    item: &PostmanItem,
    field: &RequestField,
    warnings: &mut Vec<String>,
) -> CoreRequest {
    let (method, parsed_url) = match field {
        RequestField::Full(request) => (
            request.method.clone().unwrap_or_else(|| "GET".to_string()),
            parse_url(request.url.as_ref()),
        ),
        RequestField::Url(url) => (
            "GET".to_string(),
            parse_url(Some(&UrlField::Raw(url.clone()))),
        ),
    };

    let name = if item.name.is_empty() {
        format!("{method} {}", parsed_url.url)
    } else {
        item.name.clone()
    };

    let mut request = CoreRequest::new(name, Method::new(method), parsed_url.url);
    request.query = parsed_url.query;
    request.path_params = parsed_url.path_params;
    request.scripts = map_scripts(&item.event);

    if let RequestField::Full(full) = field {
        request.headers = full.header.iter().map(map_header).collect();
        request.body = map_body(full.body.as_ref(), warnings);
        request.auth = map_auth(full.auth.as_ref(), warnings);
        request.docs = full
            .description
            .clone()
            .into_text()
            .or_else(|| item.description.clone().into_text());
    } else {
        request.docs = item.description.clone().into_text();
    }

    if matches!(request.body, Body::Graphql { .. }) {
        request.protocol = Protocol::Graphql;
    }

    request
}

fn map_header(header: &Header) -> KeyValue {
    KeyValue {
        name: header.key.clone(),
        value: header.value.clone(),
        enabled: !header.disabled,
        description: header.description.clone().into_text(),
    }
}

fn map_variable(variable: &PostmanVariable) -> Variable {
    let mut mapped = Variable::new(
        variable.key.clone(),
        variable
            .value
            .as_ref()
            .and_then(scalar_to_string)
            .unwrap_or_default(),
    );
    mapped.enabled = variable.enabled.unwrap_or(true) && !variable.disabled;
    mapped.secret = variable.kind.as_deref() == Some("secret");
    mapped
}

fn map_scripts(events: &[Event]) -> Scripts {
    let mut scripts = Scripts::default();
    for event in events {
        let Some(script) = event.script.as_ref() else {
            continue;
        };
        let Some(source) = source_of(script) else {
            continue;
        };
        match event.listen.as_deref() {
            Some("prerequest") => scripts.pre_request = Some(source),
            Some("test") => scripts.tests = Some(source),
            _ => {}
        }
    }
    scripts
}

fn source_of(script: &Script) -> Option<String> {
    script.exec.as_ref().and_then(script_source)
}

#[cfg(test)]
#[path = "collection_tests.rs"]
mod tests;
