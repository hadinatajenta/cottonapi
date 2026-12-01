use cottonapi_core::{
    Body, Collection, Folder, FormPart, FormPartKind, ImportError, ImportOutput, Item, KeyValue,
    Method, Protocol, RawLanguage, Request,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HarFile {
    log: HarLog,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HarLog {
    #[serde(default = "default_version")]
    version: String,
    #[serde(default = "default_creator")]
    creator: HarCreator,
    #[serde(default)]
    entries: Vec<HarEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HarCreator {
    name: String,
    version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HarEntry {
    #[serde(default = "default_timestamp")]
    started_date_time: String,
    #[serde(default)]
    time: f64,
    request: HarRequest,
    #[serde(default)]
    response: Option<HarResponse>,
    #[serde(default)]
    cache: HarEmptyObject,
    #[serde(default)]
    timings: HarTimings,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct HarEmptyObject {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct HarTimings {
    send: i64,
    wait: i64,
    receive: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HarRequest {
    #[serde(default)]
    method: String,
    #[serde(default)]
    url: String,
    #[serde(default = "default_http_version")]
    http_version: String,
    #[serde(default)]
    headers: Vec<HarNameValue>,
    #[serde(default)]
    query_string: Vec<HarNameValue>,
    #[serde(default)]
    cookies: Vec<HarEmptyObject>,
    #[serde(default = "default_neg_one")]
    headers_size: i64,
    #[serde(default = "default_neg_one")]
    body_size: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    post_data: Option<HarPostData>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HarResponse {
    status: u16,
    status_text: String,
    http_version: String,
    headers: Vec<HarNameValue>,
    cookies: Vec<HarEmptyObject>,
    content: HarContent,
    #[serde(rename = "redirectURL")]
    redirect_url: String,
    headers_size: i64,
    body_size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HarContent {
    size: i64,
    mime_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HarNameValue {
    name: String,
    value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HarPostData {
    #[serde(default)]
    mime_type: String,
    #[serde(default)]
    text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    params: Vec<HarParam>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HarParam {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content_type: Option<String>,
}

fn default_version() -> String {
    "1.2".to_string()
}

fn default_creator() -> HarCreator {
    HarCreator {
        name: "CottonAPI".to_string(),
        version: "0.1.0".to_string(),
    }
}

fn default_timestamp() -> String {
    "1970-01-01T00:00:00.000Z".to_string()
}

fn default_http_version() -> String {
    "HTTP/1.1".to_string()
}

fn default_neg_one() -> i64 {
    -1
}

pub fn import_har_path(path: &Path) -> Result<ImportOutput, ImportError> {
    let source = fs::read_to_string(path).map_err(|error| ImportError::io(path, error))?;
    import_har_str(&source, path)
}

pub fn import_har_str(source: &str, path: &Path) -> Result<ImportOutput, ImportError> {
    let har: HarFile =
        serde_json::from_str(source).map_err(|error| ImportError::json(path, error))?;

    let collection_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("har")
        .to_string();

    let mut collection = Collection::new(collection_name.clone());
    collection.root.name = collection_name;

    let mut host_order: Vec<String> = Vec::new();
    let mut seen_hosts: HashSet<String> = HashSet::new();
    let mut entries_with_host: Vec<(String, Request)> = Vec::with_capacity(har.log.entries.len());

    for entry in &har.log.entries {
        let request = map_entry_request(&entry.request);
        let host = extract_host(&request.url);
        if !host.is_empty() && seen_hosts.insert(host.clone()) {
            host_order.push(host.clone());
        }
        entries_with_host.push((host, request));
    }

    if host_order.len() > 1 {
        let mut grouped: BTreeMap<String, Vec<Request>> = BTreeMap::new();
        for (host, request) in entries_with_host {
            let key = if host.is_empty() {
                "other".to_string()
            } else {
                host
            };
            grouped.entry(key).or_default().push(request);
        }
        for host in host_order {
            if let Some(requests) = grouped.remove(&host) {
                let mut folder = Folder::new(host);
                folder.items = requests
                    .into_iter()
                    .map(|req| Item::Request(Box::new(req)))
                    .collect();
                collection.root.items.push(Item::Folder(Box::new(folder)));
            }
        }
        for (host, requests) in grouped {
            let mut folder = Folder::new(host);
            folder.items = requests
                .into_iter()
                .map(|req| Item::Request(Box::new(req)))
                .collect();
            collection.root.items.push(Item::Folder(Box::new(folder)));
        }
    } else {
        collection.root.items = entries_with_host
            .into_iter()
            .map(|(_, req)| Item::Request(Box::new(req)))
            .collect();
    }

    Ok(ImportOutput::new(collection))
}

pub fn export_har(collection: &Collection) -> Result<String, ImportError> {
    let mut entries = Vec::new();
    collection.root.for_each_request(&mut |request| {
        if matches!(request.protocol, Protocol::Http | Protocol::Graphql) {
            entries.push(export_entry(request));
        }
    });

    let har = HarFile {
        log: HarLog {
            version: default_version(),
            creator: default_creator(),
            entries,
        },
    };

    serde_json::to_string_pretty(&har)
        .map_err(|error| ImportError::unsupported(format!("cannot serialize HAR: {error}")))
}

fn map_entry_request(raw: &HarRequest) -> Request {
    let method = if raw.method.trim().is_empty() {
        Method::new("GET")
    } else {
        Method::new(&raw.method)
    };

    let (base_url, inline_query) = split_url_query(&raw.url);
    let query = if !raw.query_string.is_empty() {
        raw.query_string
            .iter()
            .map(|q| KeyValue::new(&q.name, &q.value))
            .collect()
    } else {
        inline_query
    };

    let headers = raw
        .headers
        .iter()
        .filter(|h| !is_filtered_header(&h.name))
        .map(|h| KeyValue::new(&h.name, &h.value))
        .collect();

    let body = raw.post_data.as_ref().map(map_post_data).unwrap_or(Body::None);
    let name = format!("{} {}", method.as_str(), request_label(&base_url));

    let mut request = Request::new(name, method, base_url);
    request.query = query;
    request.headers = headers;
    request.body = body;
    request
}

fn is_filtered_header(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.starts_with(':') || trimmed.eq_ignore_ascii_case("content-length")
}

fn map_post_data(post: &HarPostData) -> Body {
    let mime = post
        .mime_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    if mime == "application/x-www-form-urlencoded" {
        let parts = if !post.params.is_empty() {
            post.params
                .iter()
                .map(|p| {
                    let mut part = FormPart::text(&p.name, p.value.as_deref().unwrap_or(""));
                    part.content_type = p.content_type.clone();
                    part
                })
                .collect()
        } else {
            parse_form_urlencoded(&post.text)
        };
        return Body::FormUrlEncoded { parts };
    }

    if mime == "multipart/form-data" {
        let parts = post
            .params
            .iter()
            .map(|p| {
                let mut part = if let Some(file_name) =
                    p.file_name.as_deref().filter(|s| !s.is_empty())
                {
                    FormPart::file(&p.name, file_name)
                } else {
                    FormPart::text(&p.name, p.value.as_deref().unwrap_or(""))
                };
                part.content_type = p.content_type.clone();
                part
            })
            .collect();
        return Body::Multipart { parts };
    }

    if post.text.is_empty() {
        return Body::None;
    }

    let language = if mime == "application/json" || mime.ends_with("+json") {
        RawLanguage::Json
    } else if mime == "application/xml" || mime == "text/xml" || mime.ends_with("+xml") {
        RawLanguage::Xml
    } else if mime == "text/html" {
        RawLanguage::Html
    } else if mime == "application/javascript" || mime == "text/javascript" {
        RawLanguage::Javascript
    } else if mime == "application/sparql-query" {
        RawLanguage::Sparql
    } else {
        RawLanguage::Text
    };

    Body::raw(language, &post.text)
}

fn export_entry(request: &Request) -> HarEntry {
    let enabled_query: Vec<HarNameValue> = request
        .query
        .iter()
        .filter(|q| q.enabled)
        .map(|q| HarNameValue {
            name: q.name.clone(),
            value: q.value.clone(),
        })
        .collect();

    let url = append_query_to_url(&request.url, &enabled_query);

    let headers: Vec<HarNameValue> = request
        .headers
        .iter()
        .filter(|h| h.enabled)
        .map(|h| HarNameValue {
            name: h.name.clone(),
            value: h.value.clone(),
        })
        .collect();

    let post_data = export_post_data(&request.body);
    let body_size = post_data
        .as_ref()
        .map(|pd| pd.text.len() as i64)
        .unwrap_or(0);

    HarEntry {
        started_date_time: default_timestamp(),
        time: 0.0,
        request: HarRequest {
            method: request.method.as_str().to_string(),
            url,
            http_version: default_http_version(),
            headers,
            query_string: enabled_query,
            cookies: Vec::new(),
            headers_size: -1,
            body_size,
            post_data,
        },
        response: Some(HarResponse {
            status: 0,
            status_text: String::new(),
            http_version: default_http_version(),
            headers: Vec::new(),
            cookies: Vec::new(),
            content: HarContent::default(),
            redirect_url: String::new(),
            headers_size: -1,
            body_size: -1,
        }),
        cache: HarEmptyObject {},
        timings: HarTimings::default(),
    }
}

fn export_post_data(body: &Body) -> Option<HarPostData> {
    match body {
        Body::None => None,
        Body::Raw { language, content } => Some(HarPostData {
            mime_type: raw_mime(*language).to_string(),
            text: content.clone(),
            params: Vec::new(),
        }),
        Body::Graphql { query, variables } => {
            let mut obj = serde_json::Map::new();
            obj.insert("query".to_string(), serde_json::Value::String(query.clone()));
            if let Some(vars) = variables.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let parsed = serde_json::from_str::<serde_json::Value>(vars)
                    .unwrap_or_else(|_| serde_json::Value::String(vars.to_string()));
                obj.insert("variables".to_string(), parsed);
            }
            let text = serde_json::Value::Object(obj).to_string();
            Some(HarPostData {
                mime_type: "application/json".to_string(),
                text,
                params: Vec::new(),
            })
        }
        Body::FormUrlEncoded { parts } => {
            let enabled: Vec<&FormPart> = parts.iter().filter(|p| p.enabled).collect();
            let params = enabled
                .iter()
                .map(|p| HarParam {
                    name: p.name.clone(),
                    value: Some(p.value.clone()),
                    file_name: None,
                    content_type: p.content_type.clone(),
                })
                .collect();
            let text = enabled
                .iter()
                .map(|p| format!("{}={}", percent_encode(&p.name), percent_encode(&p.value)))
                .collect::<Vec<_>>()
                .join("&");
            Some(HarPostData {
                mime_type: "application/x-www-form-urlencoded".to_string(),
                text,
                params,
            })
        }
        Body::Multipart { parts } => {
            let params = parts
                .iter()
                .filter(|p| p.enabled)
                .map(|p| match p.kind {
                    FormPartKind::File => HarParam {
                        name: p.name.clone(),
                        value: None,
                        file_name: Some(p.value.clone()),
                        content_type: p.content_type.clone(),
                    },
                    FormPartKind::Text => HarParam {
                        name: p.name.clone(),
                        value: Some(p.value.clone()),
                        file_name: None,
                        content_type: p.content_type.clone(),
                    },
                })
                .collect();
            Some(HarPostData {
                mime_type: "multipart/form-data".to_string(),
                text: String::new(),
                params,
            })
        }
        Body::File { parts } => parts.iter().find(|p| p.enabled).map(|part| HarPostData {
            mime_type: part
                .content_type
                .clone()
                .unwrap_or_else(|| "application/octet-stream".to_string()),
            text: String::new(),
            params: vec![HarParam {
                name: part.name.clone(),
                value: None,
                file_name: Some(part.value.clone()),
                content_type: part.content_type.clone(),
            }],
        }),
    }
}

fn raw_mime(language: RawLanguage) -> &'static str {
    match language {
        RawLanguage::Json => "application/json",
        RawLanguage::Text => "text/plain",
        RawLanguage::Xml => "application/xml",
        RawLanguage::Sparql => "application/sparql-query",
        RawLanguage::Html => "text/html",
        RawLanguage::Javascript => "application/javascript",
    }
}

fn split_url_query(raw_url: &str) -> (String, Vec<KeyValue>) {
    let Some((base, rest)) = raw_url.split_once('?') else {
        return (raw_url.to_string(), Vec::new());
    };
    let query_part = rest.split('#').next().unwrap_or(rest);
    let params = parse_form_urlencoded(query_part)
        .into_iter()
        .map(|part| KeyValue::new(part.name, part.value))
        .collect();
    (base.to_string(), params)
}

fn parse_form_urlencoded(raw: &str) -> Vec<FormPart> {
    raw.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            FormPart::text(percent_decode(k), percent_decode(v))
        })
        .collect()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((h << 4) | l);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push('%');
                out.push(hex_digit(other >> 4));
                out.push(hex_digit(other & 0x0F));
            }
        }
    }
    out
}

fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + nibble - 10) as char,
    }
}

fn append_query_to_url(base: &str, query: &[HarNameValue]) -> String {
    if query.is_empty() {
        return base.to_string();
    }
    let encoded: Vec<String> = query
        .iter()
        .map(|q| format!("{}={}", percent_encode(&q.name), percent_encode(&q.value)))
        .collect();
    let sep = if base.contains('?') { '&' } else { '?' };
    format!("{base}{sep}{}", encoded.join("&"))
}

fn extract_host(url: &str) -> String {
    let after_scheme = url.split("://").nth(1).unwrap_or("");
    after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_string()
}

fn request_label(url: &str) -> String {
    if let Some(after_scheme) = url.split("://").nth(1) {
        if let Some((_, path)) = after_scheme.split_once('/') {
            if !path.is_empty() {
                return format!("/{path}");
            }
        }
    }
    url.to_string()
}
