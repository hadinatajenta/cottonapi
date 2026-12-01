use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
pub struct PostmanCollection {
    pub info: Info,
    #[serde(default)]
    pub item: Vec<Item>,
    #[serde(default)]
    pub variable: Vec<Variable>,
    #[serde(default)]
    pub auth: Option<Auth>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Info {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(untagged)]
pub enum Description {
    #[default]
    Empty,
    Text(String),
    Document {
        #[serde(default)]
        content: String,
    },
}

impl Description {
    pub fn into_text(self) -> Option<String> {
        match self {
            Self::Empty => None,
            Self::Text(text) => Some(text).filter(|value| !value.is_empty()),
            Self::Document { content } => Some(content).filter(|value| !value.is_empty()),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub item: Vec<Item>,
    #[serde(default)]
    pub request: Option<RequestField>,
    #[serde(default)]
    pub auth: Option<Auth>,
    #[serde(default)]
    pub event: Vec<Event>,
    #[serde(default)]
    pub description: Description,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum RequestField {
    Full(Request),
    Url(String),
}

#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub url: Option<UrlField>,
    #[serde(default)]
    pub header: Vec<Header>,
    #[serde(default)]
    pub body: Option<Body>,
    #[serde(default)]
    pub auth: Option<Auth>,
    #[serde(default)]
    pub description: Description,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum UrlField {
    Raw(String),
    Structured(Url),
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Url {
    #[serde(default)]
    pub raw: Option<String>,
    #[serde(default)]
    pub protocol: Option<String>,
    #[serde(default)]
    pub host: Option<Value>,
    #[serde(default)]
    pub path: Option<Value>,
    #[serde(default)]
    pub port: Option<Value>,
    #[serde(default)]
    pub query: Vec<Query>,
    #[serde(default)]
    pub variable: Vec<Variable>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Query {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub description: Description,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PostmanEnvironment {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub values: Vec<Variable>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Variable {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Header {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub description: Description,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Body {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub raw: Option<String>,
    #[serde(default)]
    pub urlencoded: Vec<FormParam>,
    #[serde(default)]
    pub formdata: Vec<FormParam>,
    #[serde(default)]
    pub file: Option<FileBody>,
    #[serde(default)]
    pub graphql: Option<GraphqlBody>,
    #[serde(default)]
    pub options: Option<BodyOptions>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FormParam {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub src: Option<Value>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default, rename = "contentType")]
    pub content_type: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FileBody {
    #[serde(default)]
    pub src: Option<Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GraphqlBody {
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub variables: Option<Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct BodyOptions {
    #[serde(default)]
    pub raw: Option<RawOptions>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawOptions {
    #[serde(default)]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Auth {
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub bearer: Vec<Attribute>,
    #[serde(default)]
    pub basic: Vec<Attribute>,
    #[serde(default)]
    pub apikey: Vec<Attribute>,
    #[serde(default)]
    pub oauth2: Vec<Attribute>,
    #[serde(default)]
    pub oauth1: Vec<Attribute>,
    #[serde(default)]
    pub digest: Vec<Attribute>,
    #[serde(default)]
    pub ntlm: Vec<Attribute>,
    #[serde(default)]
    pub awsv4: Vec<Attribute>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Attribute {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Event {
    #[serde(default)]
    pub listen: Option<String>,
    #[serde(default)]
    pub script: Option<Script>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Script {
    #[serde(default)]
    pub exec: Option<Value>,
}

pub fn scalar_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

pub fn segments_to_strings(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => vec![text.clone()],
        Value::Array(items) => items
            .iter()
            .filter_map(|item| match item {
                Value::String(text) => Some(text.clone()),
                Value::Object(map) => map.get("value").and_then(scalar_to_string),
                _ => None,
            })
            .collect(),
        Value::Object(map) => map
            .get("value")
            .and_then(scalar_to_string)
            .map(|value| vec![value])
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

pub fn script_source(exec: &Value) -> Option<String> {
    match exec {
        Value::String(text) => Some(text.clone()).filter(|value| !value.is_empty()),
        Value::Array(lines) => {
            let joined: Vec<String> = lines.iter().filter_map(scalar_to_string).collect();
            Some(joined.join("\n")).filter(|value| !value.is_empty())
        }
        _ => None,
    }
}
