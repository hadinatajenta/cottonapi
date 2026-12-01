use crate::auth::{apply_auth, has_header};
use crate::interpolate::{interpolate, substitute_path_params};
use crate::{ExecutionContext, ExecutionError};
use cottonapi_core::{
    Auth, Body, Collection, Folder, FormPartKind, KeyValue, RawLanguage, Request, Variable,
};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedMultipartPart {
    pub name: String,
    pub content_type: Option<String>,
    pub kind: ResolvedMultipartKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ResolvedMultipartKind {
    Text(String),
    File {
        file_name: Option<String>,
        bytes: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ResolvedBody {
    None,
    Bytes(Vec<u8>),
    Multipart(Vec<ResolvedMultipartPart>),
}

#[derive(Debug)]
pub(crate) struct ResolvedRequest {
    pub method: reqwest::Method,
    pub url: url::Url,
    pub headers: Vec<(String, String)>,
    pub body: ResolvedBody,
    pub warnings: Vec<String>,
}

pub(crate) fn build_execution_context(
    collection: &Collection,
    folder_ancestors: &[&Folder],
    env_name: Option<&str>,
) -> ExecutionContext {
    let mut variables = BTreeMap::new();
    apply_variables(&collection.root.variables, &mut variables);

    if let Some(target_env) = env_name {
        if let Some(env) = collection
            .environments
            .iter()
            .find(|env| env.name.eq_ignore_ascii_case(target_env))
        {
            apply_variables(&env.variables, &mut variables);
        }
    }

    for folder in folder_ancestors {
        apply_variables(&folder.variables, &mut variables);
    }

    let mut inherited_headers = Vec::new();
    merge_key_values(&collection.root.headers, &mut inherited_headers);
    for folder in folder_ancestors {
        merge_key_values(&folder.headers, &mut inherited_headers);
    }

    let inherited_auth = folder_ancestors
        .iter()
        .rev()
        .map(|folder| &folder.auth)
        .chain(std::iter::once(&collection.root.auth))
        .find(|auth| !matches!(auth, Auth::Inherit))
        .cloned()
        .unwrap_or(Auth::None);

    let mut pre_request_scripts = Vec::new();
    let mut post_response_scripts = Vec::new();
    let mut test_scripts = Vec::new();
    let col_scope = format!("Collection: {}", collection.name);
    push_scope_scripts(
        &col_scope,
        &collection.root.scripts,
        &mut pre_request_scripts,
        &mut post_response_scripts,
        &mut test_scripts,
    );
    for folder in folder_ancestors {
        let folder_scope = format!("Folder: {}", folder.name);
        push_scope_scripts(
            &folder_scope,
            &folder.scripts,
            &mut pre_request_scripts,
            &mut post_response_scripts,
            &mut test_scripts,
        );
    }

    ExecutionContext {
        variables,
        inherited_headers,
        inherited_auth,
        timeout_ms: None,
        pre_request_scripts,
        post_response_scripts,
        test_scripts,
    }
}

fn push_scope_scripts(
    scope: &str,
    scripts: &cottonapi_core::Scripts,
    pre: &mut Vec<(String, String)>,
    post: &mut Vec<(String, String)>,
    tests: &mut Vec<(String, String)>,
) {
    if let Some(code) = &scripts.pre_request {
        if !code.trim().is_empty() {
            pre.push((scope.to_string(), code.clone()));
        }
    }
    if let Some(code) = &scripts.post_response {
        if !code.trim().is_empty() {
            post.push((scope.to_string(), code.clone()));
        }
    }
    if let Some(code) = &scripts.tests {
        if !code.trim().is_empty() {
            tests.push((scope.to_string(), code.clone()));
        }
    }
}

pub(crate) async fn resolve_request(
    request: &Request,
    context: &ExecutionContext,
) -> Result<ResolvedRequest, ExecutionError> {
    let method = reqwest::Method::from_bytes(request.method.as_str().as_bytes())
        .map_err(|err| ExecutionError::new(format!("invalid HTTP method `{}`: {err}", request.method)))?;

    let mut warnings = Vec::new();
    let mut vars = context.variables.clone();
    apply_variables(&request.variables, &mut vars);

    let interpolated_url = interpolate(&request.url, &vars, &mut warnings);
    let substituted_url = substitute_path_params(
        &interpolated_url,
        &request.path_params,
        &vars,
        &mut warnings,
    );
    let mut url = url::Url::parse(&substituted_url)
        .map_err(|err| ExecutionError::new(format!("invalid URL `{substituted_url}`: {err}")))?;

    let mut headers: Vec<(String, String)> = Vec::new();
    for header in context.inherited_headers.iter().filter(|h| h.enabled) {
        let name = interpolate(&header.name, &vars, &mut warnings);
        let value = interpolate(&header.value, &vars, &mut warnings);
        upsert_header(&mut headers, name, value);
    }
    for header in request.headers.iter().filter(|h| h.enabled) {
        let name = interpolate(&header.name, &vars, &mut warnings);
        let value = interpolate(&header.value, &vars, &mut warnings);
        upsert_header(&mut headers, name, value);
    }

    let mut query_params: Vec<(String, String)> = request
        .query
        .iter()
        .filter(|q| q.enabled)
        .map(|q| {
            (
                interpolate(&q.name, &vars, &mut warnings),
                interpolate(&q.value, &vars, &mut warnings),
            )
        })
        .collect();

    let effective_auth = match &request.auth {
        Auth::Inherit => &context.inherited_auth,
        other => other,
    };
    apply_auth(
        effective_auth,
        &vars,
        &mut headers,
        &mut query_params,
        &mut warnings,
    );

    if !query_params.is_empty() {
        let mut pairs = url.query_pairs_mut();
        for (key, value) in &query_params {
            pairs.append_pair(key, value);
        }
    }

    let body = resolve_body(&request.body, &vars, &mut headers, &mut warnings).await?;

    Ok(ResolvedRequest {
        method,
        url,
        headers,
        body,
        warnings,
    })
}

async fn resolve_body(
    body: &Body,
    vars: &BTreeMap<String, String>,
    headers: &mut Vec<(String, String)>,
    warnings: &mut Vec<String>,
) -> Result<ResolvedBody, ExecutionError> {
    match body {
        Body::None => Ok(ResolvedBody::None),
        Body::Raw { language, content } => {
            let interpolated = interpolate(content, vars, warnings);
            ensure_default_content_type(headers, raw_content_type(*language));
            Ok(ResolvedBody::Bytes(interpolated.into_bytes()))
        }
        Body::Graphql { query, variables } => {
            let interpolated_query = interpolate(query, vars, warnings);
            let mut payload = serde_json::Map::new();
            payload.insert(
                "query".to_string(),
                serde_json::Value::String(interpolated_query),
            );
            if let Some(raw_vars) = variables {
                let interpolated_vars = interpolate(raw_vars, vars, warnings);
                let trimmed = interpolated_vars.trim();
                if !trimmed.is_empty() {
                    let value = serde_json::from_str::<serde_json::Value>(trimmed)
                        .unwrap_or(serde_json::Value::String(interpolated_vars));
                    payload.insert("variables".to_string(), value);
                }
            }
            let bytes = serde_json::to_vec(&serde_json::Value::Object(payload))
                .map_err(|err| ExecutionError::new(format!("cannot encode GraphQL body: {err}")))?;
            ensure_default_content_type(headers, "application/json");
            Ok(ResolvedBody::Bytes(bytes))
        }
        Body::FormUrlEncoded { parts } => {
            let mut serializer = url::form_urlencoded::Serializer::new(String::new());
            for part in parts.iter().filter(|p| p.enabled) {
                let name = interpolate(&part.name, vars, warnings);
                let value = interpolate(&part.value, vars, warnings);
                serializer.append_pair(&name, &value);
            }
            ensure_default_content_type(headers, "application/x-www-form-urlencoded");
            Ok(ResolvedBody::Bytes(serializer.finish().into_bytes()))
        }
        Body::Multipart { parts } => {
            let mut resolved_parts = Vec::new();
            for part in parts.iter().filter(|p| p.enabled) {
                let name = interpolate(&part.name, vars, warnings);
                let value = interpolate(&part.value, vars, warnings);
                let content_type = part
                    .content_type
                    .as_deref()
                    .map(|ct| interpolate(ct, vars, warnings));
                let kind = match part.kind {
                    FormPartKind::Text => ResolvedMultipartKind::Text(value),
                    FormPartKind::File => {
                        let file_name = Path::new(&value)
                            .file_name()
                            .map(|f| f.to_string_lossy().into_owned());
                        let bytes = read_file_bytes(&value).await?;
                        ResolvedMultipartKind::File { file_name, bytes }
                    }
                };
                resolved_parts.push(ResolvedMultipartPart {
                    name,
                    content_type,
                    kind,
                });
            }
            Ok(ResolvedBody::Multipart(resolved_parts))
        }
        Body::File { parts } => {
            let Some(part) = parts.iter().find(|p| p.enabled) else {
                return Ok(ResolvedBody::None);
            };
            let path = interpolate(&part.value, vars, warnings);
            let bytes = read_file_bytes(&path).await?;
            if let Some(ct) = part.content_type.as_deref() {
                let ct = interpolate(ct, vars, warnings);
                ensure_default_content_type(headers, &ct);
            }
            Ok(ResolvedBody::Bytes(bytes))
        }
    }
}

async fn read_file_bytes(path: &str) -> Result<Vec<u8>, ExecutionError> {
    let owned_path = path.to_string();
    tokio::task::spawn_blocking(move || std::fs::read(&owned_path))
        .await
        .map_err(|err| ExecutionError::new(format!("file read task failed for `{path}`: {err}")))?
        .map_err(|err| ExecutionError::new(format!("cannot read file `{path}`: {err}")))
}

fn raw_content_type(language: RawLanguage) -> &'static str {
    match language {
        RawLanguage::Json => "application/json",
        RawLanguage::Text => "text/plain",
        RawLanguage::Xml => "application/xml",
        RawLanguage::Sparql => "application/sparql-query",
        RawLanguage::Html => "text/html",
        RawLanguage::Javascript => "application/javascript",
    }
}

fn ensure_default_content_type(headers: &mut Vec<(String, String)>, content_type: &str) {
    if !has_header(headers, "content-type") {
        headers.push(("Content-Type".to_string(), content_type.to_string()));
    }
}

fn apply_variables(source: &[Variable], target: &mut BTreeMap<String, String>) {
    for var in source.iter().filter(|v| v.enabled) {
        target.insert(var.name.clone(), var.value.clone());
    }
}

fn merge_key_values(source: &[KeyValue], target: &mut Vec<KeyValue>) {
    for kv in source.iter().filter(|kv| kv.enabled) {
        if let Some(existing) = target
            .iter_mut()
            .find(|item| item.name.eq_ignore_ascii_case(&kv.name))
        {
            *existing = kv.clone();
        } else {
            target.push(kv.clone());
        }
    }
}

fn upsert_header(headers: &mut Vec<(String, String)>, name: String, value: String) {
    if let Some((_, existing_value)) = headers
        .iter_mut()
        .find(|(existing_name, _)| existing_name.eq_ignore_ascii_case(&name))
    {
        *existing_value = value;
    } else {
        headers.push((name, value));
    }
}

#[cfg(test)]
mod tests {
    use super::{build_execution_context, resolve_request, ResolvedBody};
    use cottonapi_core::{
        Auth, Body, Collection, Environment, Folder, FormPart, KeyValue, Method, RawLanguage,
        Request, Variable,
    };

    #[test]
    fn resolves_collection_env_folder_precedence_and_inheritance() {
        let mut collection = Collection::new("api");
        collection.root.variables = vec![
            Variable::new("base", "http://root"),
            Variable::new("token", "root-tok"),
            Variable {
                name: "disabled".into(),
                value: "no".into(),
                enabled: false,
                expression: false,
                secret: false,
            },
        ];
        collection.root.headers = vec![
            KeyValue::new("X-Shared", "root"),
            KeyValue::new("X-Root", "1"),
        ];
        collection.root.auth = Auth::Bearer {
            token: "root-bearer".into(),
        };
        collection.environments = vec![Environment {
            name: "Staging".into(),
            variables: vec![Variable::new("base", "http://staging")],
        }];

        let mut outer = Folder::new("v1");
        outer.variables = vec![Variable::new("token", "outer-tok")];
        outer.headers = vec![KeyValue::new("x-shared", "outer")];
        outer.auth = Auth::Inherit;

        let mut inner = Folder::new("users");
        inner.auth = Auth::Basic {
            username: "u".into(),
            password: "p".into(),
        };

        let ctx = build_execution_context(&collection, &[&outer, &inner], Some("staging"));
        assert_eq!(ctx.variables.get("base").map(String::as_str), Some("http://staging"));
        assert_eq!(ctx.variables.get("token").map(String::as_str), Some("outer-tok"));
        assert!(!ctx.variables.contains_key("disabled"));
        assert_eq!(ctx.inherited_headers.len(), 2);
        assert_eq!(ctx.inherited_headers[0].value, "outer");
        assert!(matches!(ctx.inherited_auth, Auth::Basic { .. }));
    }

    #[tokio::test]
    async fn resolves_url_query_body_and_auth() {
        let mut req = Request::new("Create", Method::new("POST"), "{{base}}/users/:id?existing=1");
        req.variables = vec![Variable::new("id", "77")];
        req.path_params = vec![KeyValue::new("id", "{{id}}")];
        req.query = vec![KeyValue::new("verbose", "true")];
        req.body = Body::raw(RawLanguage::Json, "{\"id\":{{id}}}");
        req.auth = Auth::Inherit;

        let mut ctx = build_execution_context(&Collection::new("c"), &[], None);
        ctx.variables.insert("base".into(), "http://localhost:8080".into());
        ctx.inherited_auth = Auth::Bearer {
            token: "abc".into(),
        };

        let resolved = resolve_request(&req, &ctx).await.expect("resolve");
        assert_eq!(
            resolved.url.as_str(),
            "http://localhost:8080/users/77?existing=1&verbose=true"
        );
        assert!(resolved
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("authorization") && v == "Bearer abc"));
        assert!(resolved
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("content-type") && v == "application/json"));
        assert_eq!(resolved.body, ResolvedBody::Bytes(br#"{"id":77}"#.to_vec()));
    }

    #[tokio::test]
    async fn resolves_graphql_and_urlencoded_bodies() {
        let mut gql = Request::new("GQL", Method::new("POST"), "https://api.dev/graphql");
        gql.body = Body::Graphql {
            query: "query { user(id: {{uid}}) { id } }".into(),
            variables: Some("{\"id\": {{uid}}}".into()),
        };
        let mut ctx = build_execution_context(&Collection::new("c"), &[], None);
        ctx.variables.insert("uid".into(), "5".into());

        let resolved_gql = resolve_request(&gql, &ctx).await.expect("resolve gql");
        let ResolvedBody::Bytes(bytes) = resolved_gql.body else {
            panic!("expected bytes");
        };
        let json: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        assert_eq!(json["query"], "query { user(id: 5) { id } }");
        assert_eq!(json["variables"]["id"], 5);

        let mut form = Request::new("Form", Method::new("POST"), "https://api.dev/form");
        form.body = Body::FormUrlEncoded {
            parts: vec![FormPart::text("a", "hello world"), FormPart::text("b", "1")],
        };
        let resolved_form = resolve_request(&form, &ctx).await.expect("resolve form");
        assert_eq!(
            resolved_form.body,
            ResolvedBody::Bytes(b"a=hello+world&b=1".to_vec())
        );
    }

    #[tokio::test]
    async fn errors_on_missing_multipart_file() {
        let mut req = Request::new("Upload", Method::new("POST"), "https://api.dev/up");
        req.body = Body::Multipart {
            parts: vec![FormPart::file("file", "/nonexistent/path/to/file.bin")],
        };
        let ctx = build_execution_context(&Collection::new("c"), &[], None);
        let err = resolve_request(&req, &ctx).await.expect_err("must fail");
        assert!(err.to_string().contains("cannot read file"));
    }

    #[tokio::test]
    async fn request_variables_override_context_variables() {
        let mut request = Request::new("Override", Method::new("GET"), "{{base}}/ping");
        request.variables = vec![Variable::new("base", "https://request.example.test")];

        let mut context = build_execution_context(&Collection::new("c"), &[], None);
        context
            .variables
            .insert("base".into(), "https://context.example.test".into());

        let resolved = resolve_request(&request, &context).await.expect("resolve");
        assert_eq!(resolved.url.as_str(), "https://request.example.test/ping");
    }
}
