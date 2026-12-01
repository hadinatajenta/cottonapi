use crate::assert::evaluate_assertions;
use crate::resolve::{
    build_execution_context, resolve_request, ResolvedBody, ResolvedMultipartKind,
};
use crate::script::{self, ScriptPhase};
use crate::sse::SseParser;
use crate::{
    CollectionRunReport, EngineOptions, ExecutionContext, ExecutionError, RequestRunResult,
    ResponseData, RunOptions, ScriptLog, StreamEvent,
};
use cottonapi_core::{Collection, Folder, Item, KeyValue, Request};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE};
use reqwest::multipart::{Form, Part};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct HttpEngine {
    options: EngineOptions,
    client: reqwest::Client,
}

impl HttpEngine {
    pub fn new() -> Result<Self, ExecutionError> {
        Self::with_options(EngineOptions::default())
    }

    pub fn with_options(options: EngineOptions) -> Result<Self, ExecutionError> {
        let redirect_policy = if options.follow_redirects {
            reqwest::redirect::Policy::limited(10)
        } else {
            reqwest::redirect::Policy::none()
        };

        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(options.insecure_tls)
            .redirect(redirect_policy)
            .cookie_store(true)
            .build()
            .map_err(|err| ExecutionError::new(format!("cannot initialize HTTP client: {err}")))?;

        Ok(Self { options, client })
    }

    pub async fn execute(
        &self,
        request: &Request,
        context: &ExecutionContext,
    ) -> Result<ResponseData, ExecutionError> {
        let (_tx, cancel) = tokio::sync::watch::channel(false);
        self.execute_streaming(request, context, cancel, |_| {})
            .await
    }

    pub async fn execute_streaming<F>(
        &self,
        request: &Request,
        context: &ExecutionContext,
        mut cancel: tokio::sync::watch::Receiver<bool>,
        mut on_event: F,
    ) -> Result<ResponseData, ExecutionError>
    where
        F: FnMut(StreamEvent) + Send,
    {
        if *cancel.borrow() {
            on_event(StreamEvent::Cancelled);
            return Err(ExecutionError::new("request cancelled"));
        }

        let mut working_req = request.clone();
        let mut working_ctx = context.clone();
        let mut env_updates: BTreeMap<String, String> = BTreeMap::new();
        let mut var_updates: BTreeMap<String, String> = BTreeMap::new();
        let mut script_logs: Vec<ScriptLog> = Vec::new();
        let mut script_assertions = Vec::new();
        let mut pre_warnings: Vec<String> = Vec::new();

        let mut pre_scripts = working_ctx.pre_request_scripts.clone();
        if let Some(code) = working_req
            .scripts
            .pre_request
            .as_ref()
            .filter(|c| !c.trim().is_empty())
        {
            pre_scripts.push((format!("Request: {}", working_req.name), code.clone()));
        }

        script::run_scripts(
            ScriptPhase::PreRequest,
            &pre_scripts,
            &mut working_req,
            &mut working_ctx,
            None,
            &mut env_updates,
            &mut var_updates,
            &mut script_logs,
            &mut script_assertions,
            &mut pre_warnings,
        )
        .await;

        let mut resolved = resolve_request(&working_req, &working_ctx).await?;
        resolved.warnings.splice(0..0, pre_warnings);
        let method_str = resolved.method.as_str().to_string();
        let url_str = resolved.url.to_string();

        on_event(StreamEvent::Started {
            method: method_str,
            url: url_str,
        });

        let mut header_map = HeaderMap::new();
        for (name, value) in &resolved.headers {
            match (
                HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                (Ok(h_name), Ok(h_val)) => {
                    header_map.insert(h_name, h_val);
                }
                (Err(err), _) => {
                    resolved
                        .warnings
                        .push(format!("skipped invalid header name `{name}`: {err}"));
                }
                (_, Err(err)) => {
                    resolved
                        .warnings
                        .push(format!("skipped invalid header value for `{name}`: {err}"));
                }
            }
        }

        let timeout_ms = context.timeout_ms.unwrap_or(self.options.timeout_ms);
        let mut builder = self
            .client
            .request(resolved.method, resolved.url)
            .headers(header_map)
            .timeout(Duration::from_millis(timeout_ms));

        match resolved.body {
            ResolvedBody::None => {}
            ResolvedBody::Bytes(bytes) => {
                builder = builder.body(bytes);
            }
            ResolvedBody::Multipart(parts) => {
                let mut form = Form::new();
                for part in parts {
                    let mut mp = match part.kind {
                        ResolvedMultipartKind::Text(text) => Part::text(text),
                        ResolvedMultipartKind::File { file_name, bytes } => {
                            let p = Part::bytes(bytes);
                            match file_name {
                                Some(name) => p.file_name(name),
                                None => p,
                            }
                        }
                    };
                    if let Some(ct) = part.content_type {
                        mp = mp.mime_str(&ct).map_err(|err| {
                            ExecutionError::new(format!("invalid multipart MIME `{ct}`: {err}"))
                        })?;
                    }
                    form = form.part(part.name, mp);
                }
                builder = builder.multipart(form);
            }
        }

        let start = Instant::now();
        let mut response = tokio::select! {
            biased;
            _ = wait_for_cancel(&mut cancel) => {
                on_event(StreamEvent::Cancelled);
                return Err(ExecutionError::new("request cancelled"));
            }
            res = builder.send() => {
                match res {
                    Ok(resp) => resp,
                    Err(err) => {
                        let msg = err.to_string();
                        on_event(StreamEvent::Error(msg.clone()));
                        return Err(ExecutionError::new(msg));
                    }
                }
            }
        };

        let ttfb_ms = start.elapsed().as_millis() as u64;
        let status = response.status().as_u16();
        let status_text = response
            .status()
            .canonical_reason()
            .unwrap_or("")
            .to_string();
        let http_version = format!("{:?}", response.version());
        let final_url = response.url().to_string();
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);

        let headers: Vec<KeyValue> = response
            .headers()
            .iter()
            .map(|(name, value)| {
                KeyValue::new(
                    name.as_str(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect();

        let is_sse = content_type
            .as_deref()
            .is_some_and(|ct| ct.to_ascii_lowercase().contains("text/event-stream"));
        let _is_ndjson = content_type.as_deref().is_some_and(|ct| {
            let lower = ct.to_ascii_lowercase();
            lower.contains("application/x-ndjson") || lower.contains("application/ndjson")
        });

        on_event(StreamEvent::Headers {
            status,
            status_text: status_text.clone(),
            http_version: http_version.clone(),
            headers: headers.clone(),
            content_type: content_type.clone(),
            is_sse,
            ttfb_ms,
        });

        let mut body = Vec::new();
        let mut size_bytes = 0usize;
        let mut truncated = false;
        let mut sse_parser = SseParser::new();
        let mut sse_events = Vec::new();

        loop {
            let chunk = tokio::select! {
                biased;
                _ = wait_for_cancel(&mut cancel) => {
                    on_event(StreamEvent::Cancelled);
                    return Err(ExecutionError::new("request cancelled"));
                }
                next = response.chunk() => {
                    match next {
                        Ok(Some(bytes)) => bytes,
                        Ok(None) => break,
                        Err(err) => {
                            let msg = err.to_string();
                            on_event(StreamEvent::Error(msg.clone()));
                            return Err(ExecutionError::new(msg));
                        }
                    }
                }
            };

            size_bytes += chunk.len();
            if body.len() < self.options.max_body_bytes {
                let remaining = self.options.max_body_bytes - body.len();
                let take = chunk.len().min(remaining);
                body.extend_from_slice(&chunk[..take]);
                if take < chunk.len() {
                    truncated = true;
                }
            } else {
                truncated = true;
            }

            on_event(StreamEvent::Chunk {
                bytes: chunk.to_vec(),
                total_bytes: size_bytes,
            });

            if is_sse {
                let elapsed = start.elapsed().as_millis() as u64;
                for msg in sse_parser.push(&chunk, elapsed) {
                    on_event(StreamEvent::SseEvent(msg.clone()));
                    sse_events.push(msg);
                }
            }
        }

        if is_sse {
            let elapsed = start.elapsed().as_millis() as u64;
            if let Some(msg) = sse_parser.finish(elapsed) {
                on_event(StreamEvent::SseEvent(msg.clone()));
                sse_events.push(msg);
            }
        }

        let elapsed_ms = start.elapsed().as_millis() as u64;
        let mut data = ResponseData {
            status,
            status_text,
            http_version,
            url: final_url,
            headers,
            body,
            content_type,
            elapsed_ms,
            ttfb_ms,
            size_bytes,
            truncated,
            is_sse,
            sse_events,
            assertions: Vec::new(),
            warnings: resolved.warnings,
            script_logs,
            env_updates: env_updates.clone(),
            var_updates: var_updates.clone(),
        };
        data.assertions = evaluate_assertions(&working_req.assertions, &data);
        data.assertions.extend(script_assertions);

        let mut post_scripts = working_ctx.post_response_scripts.clone();
        if let Some(code) = working_req
            .scripts
            .post_response
            .as_ref()
            .filter(|c| !c.trim().is_empty())
        {
            post_scripts.push((format!("Request: {}", working_req.name), code.clone()));
        }
        post_scripts.extend(working_ctx.test_scripts.clone());
        if let Some(code) = working_req
            .scripts
            .tests
            .as_ref()
            .filter(|c| !c.trim().is_empty())
        {
            post_scripts.push((format!("Request Tests: {}", working_req.name), code.clone()));
        }

        let mut post_assertions = Vec::new();
        let resp_snapshot = data.clone();
        script::run_scripts(
            ScriptPhase::PostResponse,
            &post_scripts,
            &mut working_req,
            &mut working_ctx,
            Some(&resp_snapshot),
            &mut data.env_updates,
            &mut data.var_updates,
            &mut data.script_logs,
            &mut post_assertions,
            &mut data.warnings,
        )
        .await;
        data.assertions.extend(post_assertions);

        on_event(StreamEvent::Completed(Box::new(data.clone())));
        Ok(data)
    }

    pub async fn run_collection(
        &self,
        collection: &Collection,
        env_name: Option<&str>,
        options: &RunOptions,
    ) -> CollectionRunReport {
        let start = Instant::now();
        let mut state = RunnerState {
            collection,
            env_name,
            options,
            runtime_vars: BTreeMap::new(),
            results: Vec::new(),
            passed: 0,
            failed: 0,
            bailed: false,
        };

        let mut ancestors: Vec<&Folder> = Vec::new();
        let mut folder_path: Vec<String> = Vec::new();
        self.run_items(
            &collection.root.items,
            &mut ancestors,
            &mut folder_path,
            &mut state,
        )
        .await;

        CollectionRunReport {
            collection_name: collection.name.clone(),
            environment: env_name.map(str::to_string),
            total: state.results.len(),
            passed: state.passed,
            failed: state.failed,
            results: state.results,
            elapsed_ms: start.elapsed().as_millis() as u64,
        }
    }

    async fn run_items<'a>(
        &self,
        items: &'a [Item],
        ancestors: &mut Vec<&'a Folder>,
        folder_path: &mut Vec<String>,
        state: &mut RunnerState<'a>,
    ) {
        for item in items {
            if state.bailed {
                return;
            }
            match item {
                Item::Folder(folder) => {
                    ancestors.push(folder);
                    folder_path.push(folder.name.clone());
                    Box::pin(self.run_items(&folder.items, ancestors, folder_path, state)).await;
                    folder_path.pop();
                    ancestors.pop();
                }
                Item::Request(request) => {
                    if !matches_filter(request, state.options.filter.as_deref()) {
                        continue;
                    }
                    let mut ctx = build_execution_context(
                        state.collection,
                        ancestors,
                        state.env_name,
                    );
                    for (k, v) in &state.runtime_vars {
                        ctx.variables.insert(k.clone(), v.clone());
                    }
                    ctx.timeout_ms = state.options.timeout_ms;

                    let (response, error, passed) = match self.execute(request, &ctx).await {
                        Ok(resp) => {
                            for (k, v) in &resp.var_updates {
                                state.runtime_vars.insert(k.clone(), v.clone());
                            }
                            for (k, v) in &resp.env_updates {
                                state.runtime_vars.insert(k.clone(), v.clone());
                            }
                            let all_ok = resp.assertions.iter().all(|a| a.passed);
                            (Some(resp), None, all_ok)
                        }
                        Err(err) => (None, Some(err.to_string()), false),
                    };

                    if passed {
                        state.passed += 1;
                    } else {
                        state.failed += 1;
                    }

                    state.results.push(RequestRunResult {
                        folder_path: folder_path.clone(),
                        name: request.name.clone(),
                        method: request.method.as_str().to_string(),
                        url: request.url.clone(),
                        response,
                        error,
                        passed,
                    });

                    if !passed && state.options.bail_on_error {
                        state.bailed = true;
                        return;
                    }
                }
            }
        }
    }
}

struct RunnerState<'a> {
    collection: &'a Collection,
    env_name: Option<&'a str>,
    options: &'a RunOptions,
    runtime_vars: BTreeMap<String, String>,
    results: Vec<RequestRunResult>,
    passed: usize,
    failed: usize,
    bailed: bool,
}

fn matches_filter(request: &Request, filter: Option<&str>) -> bool {
    let Some(needle) = filter.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let needle_lower = needle.to_ascii_lowercase();
    request.name.to_ascii_lowercase().contains(&needle_lower)
        || request.url.to_ascii_lowercase().contains(&needle_lower)
}

async fn wait_for_cancel(cancel: &mut tokio::sync::watch::Receiver<bool>) {
    if *cancel.borrow() {
        return;
    }
    while cancel.changed().await.is_ok() {
        if *cancel.borrow() {
            return;
        }
    }
    std::future::pending::<()>().await;
}
