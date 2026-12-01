use crate::auth::Auth;
use crate::body::Body;
use crate::method::Method;
use crate::variable::{Assertion, Environment, Scripts, Variable};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyValue {
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl KeyValue {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            enabled: true,
            description: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    #[default]
    Http,
    Graphql,
    Grpc,
    WebSocket,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub protocol: Protocol,
    #[serde(default)]
    pub method: Method,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub path_params: Vec<KeyValue>,
    #[serde(default)]
    pub query: Vec<KeyValue>,
    #[serde(default)]
    pub headers: Vec<KeyValue>,
    #[serde(default)]
    pub body: Body,
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub variables: Vec<Variable>,
    #[serde(default)]
    pub post_response_variables: Vec<Variable>,
    #[serde(default)]
    pub assertions: Vec<Assertion>,
    #[serde(default)]
    pub scripts: Scripts,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            id: None,
            name: String::new(),
            protocol: Protocol::default(),
            method: Method::default(),
            url: String::new(),
            path_params: Vec::new(),
            query: Vec::new(),
            headers: Vec::new(),
            body: Body::None,
            auth: Auth::None,
            variables: Vec::new(),
            post_response_variables: Vec::new(),
            assertions: Vec::new(),
            scripts: Scripts::default(),
            docs: None,
            settings: BTreeMap::new(),
            seq: None,
            tags: Vec::new(),
            source: None,
        }
    }
}

impl Request {
    pub fn new(name: impl Into<String>, method: Method, url: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            method,
            url: url.into(),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub headers: Vec<KeyValue>,
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub variables: Vec<Variable>,
    #[serde(default)]
    pub scripts: Scripts,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u32>,
}

impl Default for Folder {
    fn default() -> Self {
        Self {
            id: None,
            name: String::new(),
            items: Vec::new(),
            headers: Vec::new(),
            auth: Auth::None,
            variables: Vec::new(),
            scripts: Scripts::default(),
            docs: None,
            seq: None,
        }
    }
}

impl Folder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn request_count(&self) -> usize {
        self.items.iter().map(Item::request_count).sum()
    }

    pub fn folder_count(&self) -> usize {
        self.items
            .iter()
            .map(|item| match item {
                Item::Folder(folder) => 1 + folder.folder_count(),
                Item::Request(_) => 0,
            })
            .sum()
    }

    pub fn for_each_request(&self, visit: &mut impl FnMut(&Request)) {
        for item in &self.items {
            match item {
                Item::Request(request) => visit(request),
                Item::Folder(folder) => folder.for_each_request(visit),
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    Request(Box<Request>),
    Folder(Box<Folder>),
}

impl Item {
    pub fn request_count(&self) -> usize {
        match self {
            Self::Request(_) => 1,
            Self::Folder(folder) => folder.request_count(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    #[serde(default = "default_format_version")]
    pub format_version: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default)]
    pub root: Folder,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub environments: Vec<Environment>,
}

impl Collection {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            format_version: default_format_version(),
            name: name.into(),
            version: None,
            root: Folder::default(),
            environments: Vec::new(),
        }
    }

    pub fn request_count(&self) -> usize {
        self.root.request_count()
    }
}

fn default_enabled() -> bool {
    true
}

fn default_format_version() -> u32 {
    1
}

#[cfg(test)]
mod tests {
    use super::{Collection, Folder, Item, KeyValue, Request};
    use crate::method::Method;

    #[test]
    fn counts_nested_requests() {
        let mut root = Folder::new("root");
        root.items.push(Item::Request(Box::new(Request::new(
            "a",
            Method::new("GET"),
            "/a",
        ))));
        let mut nested = Folder::new("nested");
        nested.items.push(Item::Request(Box::new(Request::new(
            "b",
            Method::new("POST"),
            "/b",
        ))));
        root.items.push(Item::Folder(Box::new(nested)));

        assert_eq!(root.request_count(), 2);
        assert_eq!(root.folder_count(), 1);
    }

    #[test]
    fn collects_requests_in_order() {
        let mut collection = Collection::new("api");
        collection
            .root
            .items
            .push(Item::Request(Box::new(Request::new(
                "a",
                Method::new("GET"),
                "/a",
            ))));
        let mut names = Vec::new();
        collection.root.for_each_request(&mut |request| {
            names.push(request.name.clone());
        });
        assert_eq!(names, vec!["a"]);
    }

    #[test]
    fn key_values_default_to_enabled() {
        let header: KeyValue = serde_json::from_str("{\"name\":\"Accept\"}").expect("deserialize");
        assert!(header.enabled);
    }

    #[test]
    fn legacy_request_without_id_deserializes() {
        let source = r#"{
            "name": "Ping",
            "method": "post",
            "url": "https://api.test/ping",
            "headers": [{ "name": "Accept", "value": "application/json" }]
        }"#;

        let request: Request = serde_json::from_str(source).expect("deserialize legacy request");

        assert!(request.id.is_none());
        assert_eq!(request.name, "Ping");
        assert_eq!(request.method.as_str(), "POST");
        assert_eq!(request.url, "https://api.test/ping");
        assert_eq!(request.headers.len(), 1);
        assert_eq!(request.headers[0].name, "Accept");
        assert_eq!(request.headers[0].value, "application/json");
    }

    #[test]
    fn legacy_collection_without_format_version_defaults_to_one() {
        let source = r#"{
            "name": "Legacy",
            "version": "1",
            "root": {
                "name": "Legacy",
                "items": [
                    {
                        "kind": "folder",
                        "name": "Users",
                        "items": [
                            { "kind": "request", "name": "List Users", "method": "GET", "url": "/users" }
                        ]
                    },
                    { "kind": "request", "name": "Ping", "method": "GET", "url": "/ping" }
                ]
            }
        }"#;

        let collection: Collection =
            serde_json::from_str(source).expect("deserialize legacy collection");

        assert_eq!(collection.format_version, 1);
        assert!(collection.root.id.is_none());
        assert_eq!(collection.version.as_deref(), Some("1"));
        assert_eq!(collection.request_count(), 2);
        assert_eq!(collection.root.folder_count(), 1);

        let Item::Folder(folder) = &collection.root.items[0] else {
            panic!("expected folder item");
        };
        assert!(folder.id.is_none());

        let Item::Request(request) = &collection.root.items[1] else {
            panic!("expected request item");
        };
        assert!(request.id.is_none());
        assert_eq!(request.name, "Ping");
    }

    #[test]
    fn request_and_folder_ids_round_trip() {
        let request_id = "01H8XQ4Z9K7M2N5P8R3T6V0W1Y";
        let folder_id = "01H8XQ4Z9K7M2N5P8R3T6V0W2Z";

        let mut request = Request::new("Ping", Method::new("GET"), "/ping");
        request.id = Some(request_id.to_string());

        let encoded_request = serde_json::to_string(&request).expect("serialize request");
        let decoded_request: Request =
            serde_json::from_str(&encoded_request).expect("deserialize request");
        assert_eq!(decoded_request.id.as_deref(), Some(request_id));
        assert_eq!(decoded_request, request);

        let mut folder = Folder::new("Users");
        folder.id = Some(folder_id.to_string());
        folder.items.push(Item::Request(Box::new(request)));

        let encoded_folder = serde_json::to_string(&folder).expect("serialize folder");
        let decoded_folder: Folder =
            serde_json::from_str(&encoded_folder).expect("deserialize folder");
        assert_eq!(decoded_folder.id.as_deref(), Some(folder_id));
        assert_eq!(decoded_folder.request_count(), 1);

        let Item::Request(nested_request) = &decoded_folder.items[0] else {
            panic!("expected request item");
        };
        assert_eq!(nested_request.id.as_deref(), Some(request_id));
    }

    #[test]
    fn collection_format_version_round_trips() {
        let default_collection = Collection::new("Team");
        assert_eq!(default_collection.format_version, 1);
        let default_value =
            serde_json::to_value(&default_collection).expect("serialize default collection");
        assert_eq!(
            default_value.get("format_version"),
            Some(&serde_json::json!(1))
        );

        let mut collection = Collection::new("Team");
        collection.format_version = 2;

        let encoded = serde_json::to_string(&collection).expect("serialize collection");
        let value: serde_json::Value =
            serde_json::from_str(&encoded).expect("parse collection json");
        assert_eq!(value.get("format_version"), Some(&serde_json::json!(2)));

        let decoded: Collection = serde_json::from_str(&encoded).expect("deserialize collection");
        assert_eq!(decoded.format_version, 2);
        assert_eq!(decoded.name, "Team");
    }

    #[test]
    fn ids_are_absent_from_json_when_none() {
        let request = Request::new("Ping", Method::new("GET"), "/ping");
        let folder = Folder::new("Users");

        let request_value = serde_json::to_value(&request).expect("serialize request without id");
        let folder_value = serde_json::to_value(&folder).expect("serialize folder without id");

        assert!(request_value.get("id").is_none());
        assert!(folder_value.get("id").is_none());
        assert!(Request::default().id.is_none());
        assert!(Folder::default().id.is_none());
    }
}
