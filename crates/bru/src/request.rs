use crate::auth_map::build_auth;
use crate::body_map::build_body;
use crate::lexer::RawBlock;
use crate::pairs::{parse_pairs, value_of, Pair};
use crate::pairs_convert;
use cottonapi_core::{ImportError, Method, Protocol, Request};
use std::path::Path;

const METHOD_BLOCKS: &[&str] = &[
    "get",
    "post",
    "put",
    "patch",
    "delete",
    "head",
    "options",
    "trace",
    "connect",
    "propfind",
    "proppatch",
    "mkcol",
    "copy",
    "move",
    "lock",
    "unlock",
    "report",
    "mkactivity",
    "search",
    "purge",
    "link",
    "unlink",
    "view",
    "http",
    "grpc",
    "ws",
];

#[derive(Debug)]
pub struct ParsedRequest {
    pub request: Request,
    pub warnings: Vec<String>,
}

pub fn build_request(path: &Path, blocks: &[RawBlock]) -> Result<ParsedRequest, ImportError> {
    let mut warnings = Vec::new();
    let meta = blocks.iter().find(|block| block.name == "meta");
    let method_block = blocks
        .iter()
        .find(|block| METHOD_BLOCKS.contains(&block.name.as_str()))
        .ok_or_else(|| {
            ImportError::parse(
                Some(path),
                Some(1),
                "missing request method block (get/post/... or http)",
            )
        })?;

    let meta_pairs = meta
        .map(|block| parse_pairs(&block.body))
        .unwrap_or_default();
    let method_pairs = parse_pairs(&method_block.body);

    let name = value_of(&meta_pairs, "name")
        .or_else(|| value_of(&method_pairs, "name"))
        .unwrap_or_else(|| file_stem(path));

    let mut request = Request::new(name, method_of(method_block, &method_pairs), "");
    request.source = Some(path.display().to_string());
    request.protocol = protocol_of(&meta_pairs, method_block);
    request.url = value_of(&method_pairs, "url").unwrap_or_default();
    request.seq = value_of(&meta_pairs, "seq").and_then(|seq| seq.parse().ok());
    request.tags = meta_pairs
        .iter()
        .find(|pair| pair.name == "tags")
        .and_then(|pair| pair.list.clone())
        .unwrap_or_default();

    for block in blocks {
        match block.name.as_str() {
            "meta" => {}
            name if METHOD_BLOCKS.contains(&name) => {}
            "params:query" => request.query = pairs_convert::to_key_values(&block.body),
            "params:path" => request.path_params = pairs_convert::to_key_values(&block.body),
            "headers" => request.headers = pairs_convert::to_key_values(&block.body),
            "vars:pre-request" => request.variables = pairs_convert::to_variables(&block.body),
            "vars:post-response" => {
                request.post_response_variables = pairs_convert::to_variables(&block.body)
            }
            "assert" => request.assertions = pairs_convert::to_assertions(&block.body),
            "script:pre-request" => request.scripts.pre_request = Some(block.body.clone()),
            "script:post-response" => request.scripts.post_response = Some(block.body.clone()),
            "tests" => request.scripts.tests = Some(block.body.clone()),
            "docs" => request.docs = Some(block.body.clone()),
            "settings" => request.settings = pairs_convert::to_settings(&block.body),
            "example" => warnings.push("response examples are not imported yet".to_string()),
            name if name.starts_with("body:") => {}
            name if name.starts_with("auth") => {}
            other => warnings.push(format!("unknown block `{other}` ignored")),
        }
    }

    request.body = build_body(blocks, &mut warnings);
    request.auth = build_auth(blocks);

    if request.url.is_empty() && request.protocol == Protocol::Http {
        warnings.push("request has no url".to_string());
    }

    Ok(ParsedRequest { request, warnings })
}

fn method_of(block: &RawBlock, pairs: &[Pair]) -> Method {
    if block.name == "http" {
        return Method::new(value_of(pairs, "method").unwrap_or_else(|| "GET".to_string()));
    }
    match block.name.as_str() {
        "grpc" => Method::new("POST"),
        "ws" => Method::new("GET"),
        other => Method::new(other),
    }
}

fn protocol_of(meta: &[Pair], block: &RawBlock) -> Protocol {
    if block.name == "grpc" {
        return Protocol::Grpc;
    }
    if block.name == "ws" {
        return Protocol::WebSocket;
    }
    match value_of(meta, "type")
        .unwrap_or_else(|| "http".to_string())
        .as_str()
    {
        "grpc" => Protocol::Grpc,
        "ws" | "websocket" => Protocol::WebSocket,
        _ => Protocol::Http,
    }
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "request".to_string())
}

#[cfg(test)]
mod tests {
    use super::build_request;
    use crate::lexer::split_blocks;
    use cottonapi_core::{Auth, Body, Protocol, RawLanguage};
    use std::path::Path;

    fn parse(source: &str) -> super::ParsedRequest {
        let blocks = split_blocks(source, None).expect("blocks");
        build_request(Path::new("demo.bru"), &blocks).expect("request")
    }

    #[test]
    fn reads_meta_method_and_url() {
        let parsed = parse(
            "meta {\n  name: Ping\n  seq: 3\n}\n\nget {\n  url: https://example.com/ping\n}\n",
        );
        assert_eq!(parsed.request.name, "Ping");
        assert_eq!(parsed.request.method.as_str(), "GET");
        assert_eq!(parsed.request.url, "https://example.com/ping");
        assert_eq!(parsed.request.seq, Some(3));
    }

    #[test]
    fn reads_query_path_headers() {
        let parsed = parse(
            "post {\n  url: https://x.dev/:id\n}\n\nparams:query {\n  page: 2\n  ~skip: 1\n}\n\nparams:path {\n  id: 7\n}\n\nheaders {\n  accept: */*\n}\n",
        );
        assert_eq!(parsed.request.query.len(), 2);
        assert!(!parsed.request.query[1].enabled);
        assert_eq!(parsed.request.path_params[0].value, "7");
        assert_eq!(parsed.request.headers[0].name, "accept");
    }

    #[test]
    fn maps_auth_blocks() {
        let parsed = parse("get {\n  url: https://x.dev\n}\n\nauth:bearer {\n  token: abc\n}\n");
        assert_eq!(
            parsed.request.auth,
            Auth::Bearer {
                token: "abc".into()
            }
        );
    }

    #[test]
    fn maps_oauth2_fields() {
        let parsed = parse(
            "get {\n  url: https://x.dev\n}\n\nauth:oauth2 {\n  grant_type: authorization_code\n  client_id: id\n  pkce: true\n}\n",
        );
        let Auth::OAuth2(oauth2) = parsed.request.auth else {
            panic!("expected oauth2");
        };
        assert_eq!(oauth2.grant_type.as_deref(), Some("authorization_code"));
        assert_eq!(oauth2.pkce, Some(true));
    }

    #[test]
    fn builds_graphql_body_with_variables() {
        let parsed = parse(
            "post {\n  url: https://x.dev/graphql\n}\n\nbody:graphql {\n  {\n    me { id }\n  }\n}\n\nbody:graphql:vars {\n  {\n    \"a\": 1\n  }\n}\n",
        );
        let Body::Graphql { query, variables } = parsed.request.body else {
            panic!("expected graphql");
        };
        assert!(query.contains("me { id }"));
        assert!(variables.unwrap_or_default().contains("\"a\": 1"));
    }

    #[test]
    fn builds_multipart_with_file_parts() {
        let parsed = parse(
            "post {\n  url: https://x.dev\n}\n\nbody:multipart-form {\n  name: file\n  file: @file(./a.png) @contentType(image/png)\n}\n",
        );
        let Body::Multipart { parts } = parsed.request.body else {
            panic!("expected multipart");
        };
        assert_eq!(parts[1].value, "./a.png");
        assert_eq!(parts[1].content_type.as_deref(), Some("image/png"));
        assert_eq!(parts[1].kind, cottonapi_core::FormPartKind::File);
    }

    #[test]
    fn collects_vars_asserts_and_scripts() {
        let parsed = parse(
            "get {\n  url: https://x.dev\n}\n\nvars:pre-request {\n  host: localhost\n}\n\nvars:post-response {\n  @token: $res.body.token\n}\n\nassert {\n  $res.status: 200\n}\n\nscript:pre-request {\n  console.log('hi')\n}\n\ntests {\n  expect(true)\n}\n\ndocs {\n  Some docs\n}\n",
        );
        assert_eq!(parsed.request.variables.len(), 1);
        assert!(parsed.request.post_response_variables[0].expression);
        assert_eq!(parsed.request.assertions[0].expression, "$res.status");
        assert!(parsed
            .request
            .scripts
            .pre_request
            .unwrap_or_default()
            .contains("console.log"));
        assert!(parsed
            .request
            .scripts
            .tests
            .unwrap_or_default()
            .contains("expect(true)"));
        assert_eq!(parsed.request.docs.as_deref(), Some("Some docs"));
    }

    #[test]
    fn maps_custom_method_block() {
        let parsed = parse("http {\n  method: propfind\n  url: https://x.dev\n}\n");
        assert_eq!(parsed.request.method.as_str(), "PROPFIND");
    }

    #[test]
    fn flags_unknown_and_example_blocks() {
        let parsed = parse(
            "get {\n  url: https://x.dev\n}\n\nexample {\n  name: one\n}\n\nweird {\n  a: b\n}\n",
        );
        assert_eq!(parsed.warnings.len(), 2);
    }

    #[test]
    fn sets_protocol_for_grpc() {
        let parsed =
            parse("meta {\n  name: g\n  type: grpc\n}\n\ngrpc {\n  url: grpc://x.dev\n}\n");
        assert_eq!(parsed.request.protocol, Protocol::Grpc);
    }

    #[test]
    fn defaults_raw_json_language() {
        let parsed = parse("post {\n  url: https://x.dev\n}\n\nbody:json {\n  {\"a\":1}\n}\n");
        let Body::Raw { language, .. } = parsed.request.body else {
            panic!("expected raw");
        };
        assert_eq!(language, RawLanguage::Json);
    }
}
