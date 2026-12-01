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
}
