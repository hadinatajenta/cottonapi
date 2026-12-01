use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use cottonapi_core::{Body, KeyValue, RawLanguage, Request};

use crate::comments::{strip, CommentSyntax};
use crate::go_args::method_chain;
use crate::go_syntax::{assignment_target, find_calls, matching_delimiter, Call, GoSource};
use crate::go_types::TypeIndex;
use crate::scan::SourceFile;
use crate::util::{join_segments, join_url, literal_in_expression, request};

const ROUTE_METHODS: &[&str] = &[
    "GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "HEAD", "Get", "Post", "Put", "Patch",
    "Delete", "Options", "Head",
];

#[derive(Debug, Clone)]
struct GroupInfo {
    prefix: String,
    tag: Option<String>,
}

#[derive(Debug, Clone)]
struct RouteInfo {
    method: String,
    path: String,
    prefix: String,
    handler: Option<String>,
    operation: Option<String>,
    tag: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct OperationSpec {
    summary: Option<String>,
    description: Option<String>,
    query_type: Option<String>,
    body_type: Option<String>,
    params: Vec<ParamSpec>,
    tags: Vec<String>,
}

#[derive(Debug, Clone)]
struct ParamSpec {
    name: String,
    location: ParamLocation,
    description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParamLocation {
    Query,
    Path,
    Header,
    Body,
    Form,
}

#[derive(Debug, Clone, Default)]
struct HandlerSpec {
    query: Vec<KeyValue>,
    headers: Vec<KeyValue>,
    path_descriptions: Vec<(String, String)>,
    body_type: Option<String>,
    form_parts: Vec<KeyValue>,
    has_json_body: bool,
}

pub fn extract_files(
    files: &[SourceFile],
    repo_base: Option<&str>,
) -> (Vec<Request>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut sources = Vec::new();
    for file in files {
        let source = match fs::read_to_string(&file.path) {
            Ok(source) => source,
            Err(error) => {
                warnings.push(format!("{}: cannot read file: {error}", file.relative));
                continue;
            }
        };
        let stripped = strip(&source, CommentSyntax::go());
        sources.push(GoSource {
            relative: file.relative.clone(),
            dir: file.path.parent().unwrap_or(Path::new("")).to_path_buf(),
            raw: source,
            stripped,
        });
    }

    let index = TypeIndex::build(&sources);
    let mut requests = Vec::new();
    for source in &sources {
        extract_source(source, &index, repo_base, &mut requests);
    }

    (requests, warnings)
}

fn extract_source(
    source: &GoSource,
    index: &TypeIndex,
    repo_base: Option<&str>,
    requests: &mut Vec<Request>,
) {
    let calls = find_calls(&source.stripped);
    let mut groups: BTreeMap<String, GroupInfo> = BTreeMap::new();

    for call in &calls {
        if call.name != "Group" {
            continue;
        }
        let Some(group) = group_from_call(call, &groups) else {
            continue;
        };
        if let Some(target) = assignment_target(&source.stripped, call.start) {
            groups.insert(target, group);
        }
    }

    for call in &calls {
        let Some(route) = route_from_call(call, &source.stripped, &groups) else {
            continue;
        };
        let built = build_request(source, index, repo_base, &route);
        requests.push(built);
    }

    collect_swaggo(source, index, repo_base, requests);
}

fn group_from_call(call: &Call, groups: &BTreeMap<String, GroupInfo>) -> Option<GroupInfo> {
    let first_literal = call.args.first().and_then(|value| literal_in_expression(value));
    if first_literal.is_none() {
        let path = call.args.get(1).and_then(|value| literal_in_expression(value))?;
        let tag = call.args.get(2).and_then(|value| literal_in_expression(value));
        return Some(GroupInfo {
            prefix: path,
            tag,
        });
    }

    let path = first_literal?;
    let parent = groups.get(&call.receiver);
    let prefix = match parent {
        Some(parent) => join_segments(&[&parent.prefix, &path]),
        None => path,
    };
    Some(GroupInfo {
        prefix,
        tag: parent.and_then(|parent| parent.tag.clone()),
    })
}

fn route_from_call(
    call: &Call,
    source: &str,
    groups: &BTreeMap<String, GroupInfo>,
) -> Option<RouteInfo> {
    let prefix = groups
        .get(&call.receiver)
        .map(|group| group.prefix.clone())
        .unwrap_or_default();
    let tag = groups.get(&call.receiver).and_then(|group| group.tag.clone());

    if call.name == "HandleFunc" {
        let path = call.args.first().and_then(|value| literal_in_expression(value))?;
        if !path.starts_with('/') && prefix.is_empty() {
            return None;
        }
        let handler = call
            .args
            .get(1)
            .map(|value| handler_name(value))
            .filter(|value| !value.is_empty());
        let methods = methods_after(source, call.end).unwrap_or_else(|| vec!["GET".to_string()]);
        return Some(RouteInfo {
            method: methods.first()?.clone(),
            path,
            prefix,
            handler,
            operation: None,
            tag,
        });
    }

    if !ROUTE_METHODS.contains(&call.name.as_str()) {
        return None;
    }

    let path = call.args.first().and_then(|value| literal_in_expression(value))?;
    if !path.starts_with('/') && prefix.is_empty() {
        return None;
    }
    let handler = call
        .args
        .get(1)
        .map(|value| handler_name(value))
        .filter(|value| !value.is_empty());
    let operation = call.args.get(2).cloned().filter(|value| value.contains('{'));

    Some(RouteInfo {
        method: call.name.to_ascii_uppercase(),
        path,
        prefix,
        handler,
        operation,
        tag,
    })
}

fn methods_after(source: &str, position: usize) -> Option<Vec<String>> {
    let tail = &source[position..];
    if let Some(chain) = method_chain(tail, "") {
        return Some(chain);
    }
    let methods_index = tail.find(".Methods(")? + ".Methods(".len();
    let rest = &tail[methods_index..];
    let expression = rest.split(')').next()?;
    let methods: Vec<String> = expression
        .split(',')
        .filter_map(literal_in_expression)
        .map(|value| value.to_ascii_uppercase())
        .filter(|value| ROUTE_METHODS.iter().any(|method| method.eq_ignore_ascii_case(value)))
        .collect();
    (!methods.is_empty()).then_some(methods)
}

fn handler_name(expression: &str) -> String {
    expression
        .trim()
        .trim_start_matches('&')
        .rsplit(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .next()
        .unwrap_or_default()
        .to_string()
}

fn build_request(
    source: &GoSource,
    index: &TypeIndex,
    repo_base: Option<&str>,
    route: &RouteInfo,
) -> Request {
    let path = join_segments(&[&route.prefix, &route.path]);
    let url = join_url(repo_base, &path);
    let mut operation = route
        .operation
        .as_deref()
        .and_then(parse_operation)
        .unwrap_or_default();

    let mut handler = HandlerSpec::default();
    if let Some(handler_name) = &route.handler {
        if let Some(function) = index.function(handler_name, &source.dir) {
            handler = infer_handler(function, index, &source.dir);
        }
    }

    let name = operation
        .summary
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| format!("{} {path}", route.method));

    let mut built = request(&route.method, url, name, Some(&source.relative));
    built.docs = operation
        .description
        .clone()
        .or_else(|| operation.summary.clone());
    built.tags = std::mem::take(&mut operation.tags);
    if let Some(tag) = &route.tag {
        if !built.tags.contains(tag) {
            built.tags.push(tag.clone());
        }
    }

    if let Some(query_type) = &operation.query_type {
        for field in index.form_fields(query_type, &source.dir) {
            let name = field
                .form_name
                .clone()
                .unwrap_or_else(|| field.name.clone());
            let value = field.example.clone().unwrap_or_default();
            built.query.push(KeyValue {
                name,
                value,
                enabled: true,
                description: field.required.then(|| String::from("required")),
            });
        }
    }

    if let Some(body_type) = &operation.body_type {
        built.body = body_from_type(index, body_type, &source.dir);
    }

    for param in &operation.params {
        match param.location {
            ParamLocation::Query => push_entry(
                &mut built.query,
                &param.name,
                "",
                param.description.clone(),
            ),
            ParamLocation::Header => push_entry(
                &mut built.headers,
                &param.name,
                "",
                param.description.clone(),
            ),
            ParamLocation::Path => {
                if let Some(existing) = built
                    .path_params
                    .iter_mut()
                    .find(|entry| entry.name == param.name)
                {
                    if existing.description.is_none() {
                        existing.description = param.description.clone();
                    }
                } else {
                    built.path_params.push(KeyValue {
                        name: param.name.clone(),
                        value: String::new(),
                        enabled: true,
                        description: param.description.clone(),
                    });
                }
            }
            ParamLocation::Body | ParamLocation::Form => {}
        }
    }

    for entry in &handler.query {
        push_entry(
            &mut built.query,
            &entry.name,
            &entry.value,
            entry.description.clone(),
        );
    }
    for entry in &handler.headers {
        push_entry(
            &mut built.headers,
            &entry.name,
            &entry.value,
            entry.description.clone(),
        );
    }
    for (name, description) in &handler.path_descriptions {
        if let Some(existing) = built
            .path_params
            .iter_mut()
            .find(|entry| &entry.name == name)
        {
            if existing.description.is_none() {
                existing.description = Some(description.clone());
            }
        }
    }

    if built.body.is_empty() {
        if let Some(body_type) = &handler.body_type {
            built.body = body_from_type(index, body_type, &source.dir);
        } else if !handler.form_parts.is_empty() {
            built.body = Body::FormUrlEncoded {
                parts: handler
                    .form_parts
                    .iter()
                    .map(|entry| cottonapi_core::FormPart::text(&entry.name, &entry.value))
                    .collect(),
            };
        } else if handler.has_json_body {
            built.body = Body::raw(RawLanguage::Json, "{}");
        }
    }

    if !built
        .headers
        .iter()
        .any(|header| header.name.eq_ignore_ascii_case("content-type"))
    {
        match &built.body {
            Body::Raw { .. } => push_entry(
                &mut built.headers,
                "Content-Type",
                "application/json",
                None,
            ),
            Body::FormUrlEncoded { .. } => push_entry(
                &mut built.headers,
                "Content-Type",
                "application/x-www-form-urlencoded",
                None,
            ),
            _ => {}
        }
    }

    built
}

fn parse_operation(expression: &str) -> Option<OperationSpec> {
    let open = expression.find('{')?;
    let close = matching_delimiter(expression, open)?;
    let body = &expression[open + 1..close];
    let mut spec = OperationSpec::default();

    for field in crate::go_syntax::split_top_level(body, ',') {
        let field = field.trim();
        if field.is_empty() {
            continue;
        }
        let Some(separator) = top_level_colon(field) else {
            continue;
        };
        let key = field[..separator].trim();
        let value = field[separator + 1..].trim();
        match key {
            "Summary" => spec.summary = literal_in_expression(value),
            "Description" => spec.description = literal_in_expression(value),
            "Query" => spec.query_type = Some(value.to_string()),
            "Body" => spec.body_type = Some(value.to_string()),
            "Params" => spec.params = parse_params(value),
            "Tags" => spec.tags = string_literals(value),
            _ => {}
        }
    }

    Some(spec)
}

fn top_level_colon(expression: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (index, character) in expression.char_indices() {
        match character {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

fn parse_params(expression: &str) -> Vec<ParamSpec> {
    let mut params = Vec::new();
    for call in find_calls(expression) {
        let location = match call.name.as_str() {
            "QueryParam" => ParamLocation::Query,
            "PathParam" => ParamLocation::Path,
            "HeaderParam" => ParamLocation::Header,
            _ => continue,
        };
        let Some(name) = call.args.first().and_then(|value| literal_in_expression(value)) else {
            continue;
        };
        let description = call.args.get(1).and_then(|value| literal_in_expression(value));
        params.push(ParamSpec {
            name,
            location,
            description,
        });
    }
    params
}

fn string_literals(expression: &str) -> Vec<String> {
    let chars: Vec<char> = expression.chars().collect();
    let mut literals = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if matches!(chars[index], '"' | '`') {
            if let Some((value, end)) = crate::util::read_string_literal(&chars, index) {
                literals.push(value);
                index = end;
                continue;
            }
        }
        index += 1;
    }
    literals
}

fn infer_handler(function: &crate::go_types::FunctionDef, index: &TypeIndex, dir: &Path) -> HandlerSpec {
    let mut spec = HandlerSpec::default();
    let calls = find_calls(&function.body);

    for call in &calls {
        let first = call.args.first().and_then(|value| literal_in_expression(value));
        match call.name.as_str() {
            "ShouldBindJSON" | "BindJSON" | "ShouldBind" | "Bind" => {
                spec.has_json_body = true;
                if let Some(argument) = call.args.first() {
                    let variable = argument.trim().trim_start_matches('&').trim();
                    spec.body_type = find_var_type(&function.body, variable);
                }
            }
            "Decode" => {
                if !call.args.is_empty() {
                    spec.has_json_body = true;
                    let variable = call.args[0].trim().trim_start_matches('&').trim();
                    spec.body_type = find_var_type(&function.body, variable);
                }
            }
            "ShouldBindQuery" | "ShouldBindUri" => {
                if let Some(argument) = call.args.first() {
                    let variable = argument.trim().trim_start_matches('&').trim();
                    if let Some(body_type) = find_var_type(&function.body, variable) {
                        for field in index.form_fields(&body_type, dir) {
                            let name = field
                                .form_name
                                .clone()
                                .or(field.uri_name.clone())
                                .unwrap_or_else(|| field.name.clone());
                            let value = field.example.clone().unwrap_or_default();
                            if call.name == "ShouldBindQuery" {
                                let description =
                                    field.required.then(|| String::from("required"));
                                push_entry(&mut spec.query, &name, &value, description);
                            } else {
                                spec.path_descriptions.push((name, String::new()));
                            }
                        }
                    }
                }
            }
            "Query" | "GetQuery" | "QueryArray" => {
                if let Some(name) = first {
                    push_entry(&mut spec.query, &name, "", None);
                }
            }
            "DefaultQuery" => {
                if let Some(name) = first {
                    let value = call.args.get(1).and_then(|value| literal_in_expression(value));
                    push_entry(&mut spec.query, &name, value.as_deref().unwrap_or(""), None);
                }
            }
            "GetHeader" => {
                if let Some(name) = first {
                    push_entry(&mut spec.headers, &name, "", None);
                }
            }
            "Get" => {
                if call.receiver == "Header" || function.body[..call.start].ends_with(".Header") {
                    if let Some(name) = first {
                        push_entry(&mut spec.headers, &name, "", None);
                    }
                }
            }
            "Param" => {
                if let Some(name) = first {
                    spec.path_descriptions.push((name, String::new()));
                }
            }
            "PostForm" => {
                if let Some(name) = first {
                    spec.form_parts.push(KeyValue::new(name, ""));
                }
            }
            "DefaultPostForm" => {
                if let Some(name) = first {
                    let value = call.args.get(1).and_then(|value| literal_in_expression(value));
                    spec.form_parts
                        .push(KeyValue::new(name, value.unwrap_or_default()));
                }
            }
            "FormValue" => {
                if let Some(name) = first {
                    spec.form_parts.push(KeyValue::new(name, ""));
                }
            }
            name if name.contains("Bind") => {
                if name.to_ascii_lowercase().contains("form") {
                    if let Some(argument) = call.args.last() {
                        let variable = argument.trim().trim_start_matches('&').trim();
                        if let Some(body_type) = find_var_type(&function.body, variable) {
                            for field in index.form_fields(&body_type, dir) {
                                let name = field
                                    .form_name
                                    .clone()
                                    .unwrap_or_else(|| field.name.clone());
                                spec.form_parts.push(KeyValue::new(name, ""));
                            }
                        }
                    }
                } else {
                    spec.has_json_body = true;
                    if let Some(argument) = call.args.last() {
                        let variable = argument.trim().trim_start_matches('&').trim();
                        spec.body_type = find_var_type(&function.body, variable);
                    }
                }
            }
            _ => {}
        }
    }

    spec
}

fn find_var_type(body: &str, variable: &str) -> Option<String> {
    let var_pattern = format!("var {variable} ");
    if let Some(start) = body.find(&var_pattern) {
        let rest = &body[start + var_pattern.len()..];
        let value = rest
            .split(|character: char| character.is_whitespace() || matches!(character, '=' | ';'))
            .next()
            .unwrap_or_default();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }

    let assign_pattern = format!("{variable} :=");
    if let Some(start) = body.find(&assign_pattern) {
        let rest = body[start + assign_pattern.len()..].trim_start();
        if let Some(inner) = rest.strip_prefix("new(") {
            let name: String = inner
                .chars()
                .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
                .collect();
            return (!name.is_empty()).then_some(name);
        }
        let candidate = rest
            .split(['{', '\n', ';'])
            .next()
            .unwrap_or_default()
            .trim()
            .trim_start_matches('&')
            .trim();
        if !candidate.is_empty() {
            return Some(candidate.to_string());
        }
    }
    None
}

fn body_from_type(index: &TypeIndex, expression: &str, dir: &Path) -> Body {
    match index.json_skeleton(expression, dir) {
        Some(value) => Body::raw(
            RawLanguage::Json,
            serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string()),
        ),
        None => Body::raw(RawLanguage::Json, "{}"),
    }
}

fn push_entry(
    entries: &mut Vec<KeyValue>,
    name: &str,
    value: &str,
    description: Option<String>,
) {
    if let Some(existing) = entries.iter_mut().find(|entry| entry.name == name) {
        if existing.value.trim().is_empty() && !value.trim().is_empty() {
            existing.value = value.to_string();
        }
        if existing.description.is_none() {
            existing.description = description;
        }
        return;
    }
    entries.push(KeyValue {
        name: name.to_string(),
        value: value.to_string(),
        enabled: true,
        description,
    });
}

fn collect_swaggo(
    source: &GoSource,
    index: &TypeIndex,
    repo_base: Option<&str>,
    requests: &mut Vec<Request>,
) {
    let mut summary: Option<String> = None;
    let mut description: Option<String> = None;
    let mut accept: Option<String> = None;
    let mut produce: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut params: Vec<(String, ParamLocation, Option<String>, String)> = Vec::new();

    for line in source.raw.lines() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("//") {
            if !trimmed.is_empty() && !trimmed.starts_with("package") {
                summary = None;
                description = None;
                accept = None;
                produce = None;
                tags.clear();
                params.clear();
            }
            continue;
        }
        let content = trimmed.trim_start_matches('/').trim();
        if let Some(value) = content.strip_prefix("@Summary") {
            summary = non_empty(value);
        } else if let Some(value) = content.strip_prefix("@Description") {
            description = non_empty(value);
        } else if let Some(value) = content.strip_prefix("@Accept") {
            accept = non_empty(value);
        } else if let Some(value) = content.strip_prefix("@Produce") {
            produce = non_empty(value);
        } else if let Some(value) = content.strip_prefix("@Tags") {
            tags = value
                .split(',')
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(str::to_string)
                .collect();
        } else if let Some(value) = content.strip_prefix("@Param") {
            if let Some(param) = parse_swag_param(value) {
                params.push(param);
            }
        } else if let Some(value) = content.strip_prefix("@Router") {
            let mut parts = value.split_whitespace();
            let Some(route_path) = parts.next() else {
                continue;
            };
            let Some(method_token) = parts.next() else {
                continue;
            };
            let method = method_token
                .trim_start_matches('[')
                .trim_end_matches(']')
                .to_ascii_uppercase();
            if !ROUTE_METHODS.iter().any(|known| known.eq_ignore_ascii_case(&method)) {
                continue;
            }
            let url = join_url(repo_base, route_path);
            let name = summary
                .take()
                .unwrap_or_else(|| format!("{method} {route_path}"));
            let mut built = request(&method, url, name, Some(&source.relative));
            built.docs = description.take();
            built.tags = std::mem::take(&mut tags);
            if let Some(content_type) = &accept {
                if content_type.contains("json") {
                    push_entry(
                        &mut built.headers,
                        "Content-Type",
                        "application/json",
                        None,
                    );
                }
            }
            if let Some(content_type) = &produce {
                if content_type.contains("json") {
                    push_entry(&mut built.headers, "Accept", "application/json", None);
                }
            }
            let mut form_parts = Vec::new();
            for (name, location, description, data_type) in params.drain(..) {
                match location {
                    ParamLocation::Query => {
                        push_entry(&mut built.query, &name, "", description)
                    }
                    ParamLocation::Header => {
                        push_entry(&mut built.headers, &name, "", description)
                    }
                    ParamLocation::Path => {
                        if let Some(existing) = built
                            .path_params
                            .iter_mut()
                            .find(|entry| entry.name == name)
                        {
                            if existing.description.is_none() {
                                existing.description = description;
                            }
                        } else {
                            built.path_params.push(KeyValue {
                                name,
                                value: String::new(),
                                enabled: true,
                                description,
                            });
                        }
                    }
                    ParamLocation::Body => {
                        built.body = body_from_type(index, &data_type, &source.dir);
                    }
                    ParamLocation::Form => {
                        form_parts.push(cottonapi_core::FormPart::text(name, ""));
                    }
                }
            }
            if built.body.is_empty() && !form_parts.is_empty() {
                built.body = Body::FormUrlEncoded { parts: form_parts };
            }
            requests.push(built);
            summary = None;
            description = None;
            accept = None;
            produce = None;
            tags.clear();
            params.clear();
        }
    }
}

fn parse_swag_param(
    value: &str,
) -> Option<(String, ParamLocation, Option<String>, String)> {
    let mut parts = value.split_whitespace();
    let name = parts.next()?.trim();
    let location = parts.next()?.trim();
    let data_type = parts.next()?.trim();
    let _required = parts.next();
    let description = parts
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches('"')
        .to_string();
    let description = (!description.is_empty()).then_some(description);
    let location = match location {
        "query" => ParamLocation::Query,
        "path" => ParamLocation::Path,
        "header" => ParamLocation::Header,
        "body" => ParamLocation::Body,
        "formData" => ParamLocation::Form,
        _ => return None,
    };
    Some((
        name.to_string(),
        location,
        description,
        data_type.to_string(),
    ))
}

fn non_empty(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}
