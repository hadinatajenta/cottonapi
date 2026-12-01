mod assert;
mod auth;
mod client;
mod interpolate;
mod resolve;
mod script;
mod sse;

pub use client::HttpEngine;
pub use sse::SseParser;

use cottonapi_core::{Auth, Collection, Folder, KeyValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone)]
pub struct EngineOptions {
    pub timeout_ms: u64,
    pub follow_redirects: bool,
    pub insecure_tls: bool,
    pub max_body_bytes: usize,
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            timeout_ms: 30_000,
            follow_redirects: true,
            insecure_tls: false,
            max_body_bytes: 16 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ExecutionContext {
    pub variables: BTreeMap<String, String>,
    pub inherited_headers: Vec<KeyValue>,
    pub inherited_auth: Auth,
    pub timeout_ms: Option<u64>,
    pub pre_request_scripts: Vec<(String, String)>,
    pub post_response_scripts: Vec<(String, String)>,
    pub test_scripts: Vec<(String, String)>,
}

impl ExecutionContext {
    pub fn from_collection_path(
        collection: &Collection,
        folder_ancestors: &[&Folder],
        env_name: Option<&str>,
    ) -> Self {
        resolve::build_execution_context(collection, folder_ancestors, env_name)
    }
}

#[derive(Debug, Clone)]
pub struct ExecutionError(String);

impl ExecutionError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for ExecutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ExecutionError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SseMessage {
    pub event: Option<String>,
    pub data: String,
    pub id: Option<String>,
    pub retry: Option<u64>,
    pub received_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssertionResult {
    pub expression: String,
    pub expected: String,
    pub actual: String,
    pub passed: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptLog {
    pub level: String,
    pub scope: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResponseData {
    pub status: u16,
    pub status_text: String,
    pub http_version: String,
    pub url: String,
    pub headers: Vec<KeyValue>,
    pub body: Vec<u8>,
    pub content_type: Option<String>,
    pub elapsed_ms: u64,
    pub ttfb_ms: u64,
    pub size_bytes: usize,
    pub truncated: bool,
    pub is_sse: bool,
    pub sse_events: Vec<SseMessage>,
    pub assertions: Vec<AssertionResult>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub script_logs: Vec<ScriptLog>,
    #[serde(default)]
    pub env_updates: BTreeMap<String, String>,
    #[serde(default)]
    pub var_updates: BTreeMap<String, String>,
}

impl ResponseData {
    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn pretty_body(&self) -> String {
        let text = self.body_text();
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Ok(pretty) = serde_json::to_string_pretty(&value) {
                return pretty;
            }
        }
        text
    }
}

#[derive(Debug, Clone)]
pub enum StreamEvent {
    Started {
        method: String,
        url: String,
    },
    Headers {
        status: u16,
        status_text: String,
        http_version: String,
        headers: Vec<KeyValue>,
        content_type: Option<String>,
        is_sse: bool,
        ttfb_ms: u64,
    },
    Chunk {
        bytes: Vec<u8>,
        total_bytes: usize,
    },
    SseEvent(SseMessage),
    Completed(Box<ResponseData>),
    Cancelled,
    Error(String),
}

#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    pub filter: Option<String>,
    pub bail_on_error: bool,
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestRunResult {
    pub folder_path: Vec<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub response: Option<ResponseData>,
    pub error: Option<String>,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionRunReport {
    pub collection_name: String,
    pub environment: Option<String>,
    pub results: Vec<RequestRunResult>,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub elapsed_ms: u64,
}

#[cfg(test)]
mod integration_tests;
