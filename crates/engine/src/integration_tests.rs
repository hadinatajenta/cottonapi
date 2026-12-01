use crate::{EngineOptions, HttpEngine, RunOptions, StreamEvent};
use cottonapi_core::{
    ApiKeyPlacement, Assertion, Auth, Body, Collection, Environment, Folder, Item, KeyValue,
    Method, RawLanguage, Request, Variable,
};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_server<F, Fut>(handler: F) -> String
where
    F: Fn(String) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = Vec<u8>> + Send,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let handler = Arc::new(handler);

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let handler = Arc::clone(&handler);
            tokio::spawn(async move {
                let raw = read_http_request(&mut socket).await;
                let response = handler(raw).await;
                let _ = socket.write_all(&response).await;
                let _ = socket.shutdown().await;
            });
        }
    });

    format!("http://{addr}")
}

async fn read_http_request(socket: &mut tokio::net::TcpStream) -> String {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    let mut content_length: Option<usize> = None;
    let mut header_end: Option<usize> = None;

    loop {
        let Ok(n) = socket.read(&mut tmp).await else {
            break;
        };
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);

        if header_end.is_none() {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let end = pos + 4;
                header_end = Some(end);
                let headers_str = String::from_utf8_lossy(&buf[..end]);
                for line in headers_str.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_length = v.trim().parse::<usize>().ok();
                        }
                    }
                }
            }
        }

        if let Some(end) = header_end {
            let needed = end + content_length.unwrap_or(0);
            if buf.len() >= needed {
                break;
            }
        }
    }

    String::from_utf8_lossy(&buf).into_owned()
}

#[tokio::test]
async fn executes_get_post_and_auth_requests() {
    let base_url = spawn_server(|raw_req| async move {
        let first_line = raw_req.lines().next().unwrap_or("");
        let body = raw_req.split("\r\n\r\n").nth(1).unwrap_or("");
        let lower = raw_req.to_ascii_lowercase();
        let payload = serde_json::json!({
            "line": first_line,
            "has_bearer": lower.contains("authorization: bearer tok-1"),
            "has_basic": lower.contains("authorization: basic ") && raw_req.contains("Basic dTpw"),
            "has_apikey_header": lower.contains("x-api-key: k-hdr"),
            "body": body,
        })
        .to_string();
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        )
        .into_bytes()
    })
    .await;

    let engine = HttpEngine::new().expect("engine");
    let ctx = crate::ExecutionContext::default();

    let mut get_req = Request::new("Get", Method::new("GET"), format!("{base_url}/items"));
    get_req.query = vec![KeyValue::new("page", "2")];
    get_req.auth = Auth::Bearer {
        token: "tok-1".into(),
    };
    get_req.assertions = vec![
        Assertion::new("res.status", "200"),
        Assertion::new("res.body.has_bearer", "true"),
        Assertion::new("res.body.line", "contains page=2"),
    ];

    let resp = engine.execute(&get_req, &ctx).await.expect("execute get");
    assert_eq!(resp.status, 200);
    assert!(resp.assertions.iter().all(|a| a.passed));

    let mut post_req = Request::new("Post", Method::new("POST"), format!("{base_url}/items"));
    post_req.auth = Auth::Basic {
        username: "u".into(),
        password: "p".into(),
    };
    post_req.body = Body::raw(RawLanguage::Json, "{\"hello\":\"world\"}");
    post_req.assertions = vec![
        Assertion::new("res.body.has_basic", "true"),
        Assertion::new("res.body.body", "contains world"),
    ];
    let post_resp = engine.execute(&post_req, &ctx).await.expect("execute post");
    assert!(post_resp.assertions.iter().all(|a| a.passed));

    let mut key_hdr = Request::new("KeyHdr", Method::new("GET"), format!("{base_url}/key"));
    key_hdr.auth = Auth::ApiKey {
        key: "X-Api-Key".into(),
        value: "k-hdr".into(),
        placement: ApiKeyPlacement::Header,
    };
    let key_resp = engine.execute(&key_hdr, &ctx).await.expect("execute key hdr");
    let json: serde_json::Value = serde_json::from_slice(&key_resp.body).expect("json");
    assert_eq!(json["has_apikey_header"], true);

    let mut key_qry = Request::new("KeyQry", Method::new("GET"), format!("{base_url}/key"));
    key_qry.auth = Auth::ApiKey {
        key: "api_key".into(),
        value: "q123".into(),
        placement: ApiKeyPlacement::Query,
    };
    let qry_resp = engine.execute(&key_qry, &ctx).await.expect("execute key qry");
    let json: serde_json::Value = serde_json::from_slice(&qry_resp.body).expect("json");
    assert!(json["line"].as_str().unwrap_or("").contains("api_key=q123"));
}

#[tokio::test]
async fn streams_sse_events_incrementally() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let _ = read_http_request(&mut socket).await;
        let _ = socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n")
            .await;
        let _ = socket.write_all(b"event: tick\ndata: one\n\n").await;
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        let _ = socket.write_all(b"data: two\n\n").await;
        let _ = socket.shutdown().await;
    });

    let engine = HttpEngine::new().expect("engine");
    let req = Request::new("SSE", Method::new("GET"), format!("http://{addr}/events"));
    let (_tx, cancel) = tokio::sync::watch::channel(false);
    let mut events = Vec::new();
    let resp = engine
        .execute_streaming(&req, &crate::ExecutionContext::default(), cancel, |ev| {
            events.push(ev);
        })
        .await
        .expect("sse");

    assert!(resp.is_sse);
    assert_eq!(resp.sse_events.len(), 2);
    assert_eq!(resp.sse_events[0].event.as_deref(), Some("tick"));
    assert_eq!(resp.sse_events[0].data, "one");
    assert_eq!(resp.sse_events[1].data, "two");
    assert!(events.iter().any(|e| matches!(e, StreamEvent::Started { .. })));
    assert!(events.iter().any(|e| matches!(e, StreamEvent::Headers { is_sse: true, .. })));
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, StreamEvent::SseEvent(_)))
            .count(),
        2
    );
    assert!(events.iter().any(|e| matches!(e, StreamEvent::Completed(_))));
}

#[tokio::test]
async fn cancels_inflight_request_and_truncates_large_body() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let _ = read_http_request(&mut socket).await;
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let _ = socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
            .await;
    });

    let engine = HttpEngine::new().expect("engine");
    let req = Request::new("Slow", Method::new("GET"), format!("http://{addr}/slow"));
    let (tx, cancel) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let _ = tx.send(true);
    });

    let mut saw_cancelled = false;
    let err = engine
        .execute_streaming(&req, &crate::ExecutionContext::default(), cancel, |ev| {
            if matches!(ev, StreamEvent::Cancelled) {
                saw_cancelled = true;
            }
        })
        .await
        .expect_err("must cancel");
    assert!(saw_cancelled);
    assert!(err.to_string().contains("cancelled"));

    let big_url = spawn_server(|_| async {
        let body = "abcdefghij".repeat(10);
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .into_bytes()
    })
    .await;

    let small_engine = HttpEngine::with_options(EngineOptions {
        max_body_bytes: 16,
        ..EngineOptions::default()
    })
    .expect("engine");
    let big_req = Request::new("Big", Method::new("GET"), format!("{big_url}/big"));
    let resp = small_engine
        .execute(&big_req, &crate::ExecutionContext::default())
        .await
        .expect("big");
    assert!(resp.truncated);
    assert_eq!(resp.body.len(), 16);
    assert_eq!(resp.size_bytes, 100);
}

#[tokio::test]
async fn runs_collection_with_filter_env_and_bail() {
    let base_url = spawn_server(|raw| async move {
        let line = raw.lines().next().unwrap_or("");
        if line.contains("/fail") {
            return b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 4\r\nConnection: close\r\n\r\nfail".to_vec();
        }
        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_vec()
    })
    .await;

    let mut collection = Collection::new("Suite");
    collection.environments.push(Environment {
        name: "local".into(),
        variables: vec![Variable::new("base", &base_url)],
    });

    let mut r1 = Request::new("First", Method::new("GET"), "{{base}}/ok");
    r1.assertions = vec![Assertion::new("res.status", "200")];

    let mut r2 = Request::new("Broken", Method::new("GET"), "{{base}}/fail");
    r2.assertions = vec![Assertion::new("res.status", "200")];

    let mut r3 = Request::new("After", Method::new("GET"), "{{base}}/after");
    r3.assertions = vec![Assertion::new("res.status", "200")];

    let mut folder = Folder::new("Group");
    folder.items.push(Item::Request(Box::new(r2)));
    folder.items.push(Item::Request(Box::new(r3)));

    collection.root.items.push(Item::Request(Box::new(r1)));
    collection.root.items.push(Item::Folder(Box::new(folder)));

    let engine = HttpEngine::new().expect("engine");

    let filtered = engine
        .run_collection(
            &collection,
            Some("LOCAL"),
            &RunOptions {
                filter: Some("first".into()),
                bail_on_error: false,
                timeout_ms: Some(5000),
            },
        )
        .await;
    assert_eq!(filtered.total, 1);
    assert_eq!(filtered.passed, 1);
    assert_eq!(filtered.failed, 0);

    let bailed = engine
        .run_collection(
            &collection,
            Some("local"),
            &RunOptions {
                filter: None,
                bail_on_error: true,
                timeout_ms: None,
            },
        )
        .await;
    assert_eq!(bailed.total, 2);
    assert_eq!(bailed.passed, 1);
    assert_eq!(bailed.failed, 1);
    assert_eq!(bailed.results[1].folder_path, vec!["Group"]);
}

#[tokio::test]
async fn executes_collection_and_request_scripts_with_crypto_and_tests() {
    let base_url = spawn_server(|raw| async move {
        let lower = raw.to_ascii_lowercase();
        let has_sig = lower.contains("x-signature:") && lower.contains("x-col-header: col-ok");
        let payload = serde_json::json!({
            "has_sig": has_sig,
            "token": "jwt-xyz-999"
        })
        .to_string();
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        )
        .into_bytes()
    })
    .await;

    let mut collection = Collection::new("ScriptSuite");
    collection.root.scripts.pre_request = Some(
        r#"
        req.setHeader("X-Col-Header", "col-ok");
        bru.setVar("path_seg", "signed");
        "#
        .into(),
    );

    let mut req = Request::new("SignedCall", Method::new("GET"), "{{base}}/{{path_seg}}");
    req.scripts.pre_request = Some(
        r#"
        const crypto = require('crypto');
        const sig = crypto.createHash('sha256').update('cottonapi').digest('hex');
        req.setHeader("X-Signature", sig);
        console.log("pre", sig.slice(0, 8));
        "#
        .into(),
    );
    req.scripts.post_response = Some(
        r#"
        const data = res.getBody();
        bru.setEnvVar("auth_token", data.token);
        console.info("saved", bru.getEnvVar("auth_token"));
        "#
        .into(),
    );
    req.scripts.tests = Some(
        r#"
        pm.test("signature reached server", () => {
            pm.expect(res.body.has_sig).to.be.true;
        });
        test("token present", () => {
            expect(pm.response.json()).to.have.property("token", "jwt-xyz-999");
        });
        "#
        .into(),
    );

    collection.root.items.push(Item::Request(Box::new(req.clone())));
    let mut ctx = crate::ExecutionContext::from_collection_path(&collection, &[], None);
    ctx.variables.insert("base".into(), base_url);

    let engine = HttpEngine::new().expect("engine");
    let resp = engine.execute(&req, &ctx).await.expect("execute scripted");
    assert_eq!(resp.status, 200);
    assert_eq!(
        resp.env_updates.get("auth_token").map(String::as_str),
        Some("jwt-xyz-999")
    );
    assert_eq!(resp.assertions.len(), 2);
    assert!(resp.assertions.iter().all(|a| a.passed));
    assert_eq!(resp.script_logs.len(), 2);
}
