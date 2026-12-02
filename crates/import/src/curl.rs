use cottonapi_core::{
    ApiKeyPlacement, Auth, Body, FormPart, FormPartKind, ImportError, KeyValue, Method, RawLanguage,
    Request,
};

pub fn looks_like_curl(input: &str) -> bool {
    let trimmed = strip_shell_prompt(input);
    let mut parts = trimmed.split_whitespace();
    let Some(first) = parts.next() else {
        return false;
    };
    is_curl_binary(first) && parts.next().is_some()
}

fn strip_shell_prompt(input: &str) -> &str {
    let trimmed = input.trim();
    if let Some(rest) = trimmed.strip_prefix('$') {
        let after = rest.trim_start();
        if after
            .split_whitespace()
            .next()
            .is_some_and(is_curl_binary)
        {
            return after;
        }
    }
    trimmed
}

fn is_curl_binary(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower == "curl"
        || lower == "curl.exe"
        || lower.ends_with("/curl")
        || lower.ends_with("\\curl")
        || lower.ends_with("\\curl.exe")
}

pub fn parse_curl(input: &str) -> Result<Request, ImportError> {
    let normalized = strip_shell_prompt(input);
    let tokens = tokenize_shell(normalized)?;
    if tokens.is_empty() {
        return Err(ImportError::parse(None, None, "empty curl command"));
    }

    let cmd = tokens[0].as_str();
    if !is_curl_binary(cmd) {
        return Err(ImportError::parse(
            None,
            None,
            format!("expected `curl` command, got `{cmd}`"),
        ));
    }

    let mut explicit_method: Option<Method> = None;
    let mut force_get = false;
    let mut url: Option<String> = None;
    let mut headers: Vec<KeyValue> = Vec::new();
    let mut auth = Auth::None;
    let mut data_chunks: Vec<(bool, String)> = Vec::new();
    let mut multipart_parts: Vec<FormPart> = Vec::new();
    let mut positional_only = false;

    let mut idx = 1usize;
    while idx < tokens.len() {
        let tok = &tokens[idx];
        idx += 1;

        if positional_only {
            if url.is_none() {
                url = Some(tok.clone());
            }
            continue;
        }

        if tok == "--" {
            positional_only = true;
            continue;
        }

        if !tok.starts_with('-') || tok == "-" {
            if url.is_none() {
                url = Some(tok.clone());
            }
            continue;
        }

        // Long flags (--flag or --flag=value)
        if tok.starts_with("--") {
            let (flag, attached_val) = match tok.split_once('=') {
                Some((f, v)) => (f, Some(v.to_string())),
                None => (tok.as_str(), None),
            };

            match flag {
                "--request" => {
                    let val = take_arg(attached_val, &tokens, &mut idx, flag)?;
                    explicit_method = Some(Method::new(val));
                }
                "--url" => {
                    let val = take_arg(attached_val, &tokens, &mut idx, flag)?;
                    url = Some(val);
                }
                "--header" => {
                    let val = take_arg(attached_val, &tokens, &mut idx, flag)?;
                    apply_header_arg(&val, &mut headers, &mut auth);
                }
                "--data" | "--data-raw" | "--data-binary" | "--data-ascii" => {
                    let val = take_arg(attached_val, &tokens, &mut idx, flag)?;
                    data_chunks.push((false, val));
                }
                "--json" => {
                    let val = take_arg(attached_val, &tokens, &mut idx, flag)?;
                    if find_content_type(&headers).is_none() {
                        headers.push(KeyValue::new("Content-Type", "application/json"));
                    }
                    if !headers
                        .iter()
                        .any(|header| header.name.eq_ignore_ascii_case("accept"))
                    {
                        headers.push(KeyValue::new("Accept", "application/json"));
                    }
                    data_chunks.push((false, val));
                }
                "--data-urlencode" => {
                    let val = take_arg(attached_val, &tokens, &mut idx, flag)?;
                    data_chunks.push((true, val));
                }
                "--form" | "--form-string" => {
                    let val = take_arg(attached_val, &tokens, &mut idx, flag)?;
                    if let Some(part) = parse_form_part(&val, flag == "--form") {
                        multipart_parts.push(part);
                    }
                }
                "--user" => {
                    let val = take_arg(attached_val, &tokens, &mut idx, flag)?;
                    auth = parse_basic_user(&val);
                }
                "--user-agent" => {
                    let val = take_arg(attached_val, &tokens, &mut idx, flag)?;
                    headers.push(KeyValue::new("User-Agent", val));
                }
                "--cookie" => {
                    let val = take_arg(attached_val, &tokens, &mut idx, flag)?;
                    headers.push(KeyValue::new("Cookie", val));
                }
                "--get" => {
                    force_get = true;
                }
                "--head" => {
                    if explicit_method.is_none() {
                        explicit_method = Some(Method::new("HEAD"));
                    }
                }
                "--compressed" | "--insecure" | "--location" | "--location-trusted"
                | "--include" | "--silent" | "--show-error" | "--verbose" | "--fail"
                | "--no-buffer" | "--http1.1" | "--http2" | "--ipv4" | "--ipv6" | "--raw" => {}
                "--connect-timeout" | "--max-time" | "--output" | "--proxy" | "--referer"
                | "--resolve" | "--cacert" | "--cert" | "--key" | "--cookie-jar"
                | "--dump-header" | "--write-out" => {
                    let _ = take_arg(attached_val, &tokens, &mut idx, flag)?;
                }
                _ => {
                    // Ignore unknown long flags cleanly; if no '=' attached, don't greedily swallow URL.
                }
            }
            continue;
        }

        // Short flags (-X, -XPOST, -sSL, etc.)
        let short_body = &tok[1..];
        for (char_pos, ch) in short_body.char_indices() {
            let rest = &short_body[char_pos + ch.len_utf8()..];
            match ch {
                'X' => {
                    let val = take_short_arg(rest, &tokens, &mut idx, "-X")?;
                    explicit_method = Some(Method::new(val));
                    break;
                }
                'H' => {
                    let val = take_short_arg(rest, &tokens, &mut idx, "-H")?;
                    apply_header_arg(&val, &mut headers, &mut auth);
                    break;
                }
                'd' => {
                    let val = take_short_arg(rest, &tokens, &mut idx, "-d")?;
                    data_chunks.push((false, val));
                    break;
                }
                'F' => {
                    let val = take_short_arg(rest, &tokens, &mut idx, "-F")?;
                    if let Some(part) = parse_form_part(&val, true) {
                        multipart_parts.push(part);
                    }
                    break;
                }
                'u' => {
                    let val = take_short_arg(rest, &tokens, &mut idx, "-u")?;
                    auth = parse_basic_user(&val);
                    break;
                }
                'A' => {
                    let val = take_short_arg(rest, &tokens, &mut idx, "-A")?;
                    headers.push(KeyValue::new("User-Agent", val));
                    break;
                }
                'b' => {
                    let val = take_short_arg(rest, &tokens, &mut idx, "-b")?;
                    headers.push(KeyValue::new("Cookie", val));
                    break;
                }
                'G' => {
                    force_get = true;
                }
                'I' => {
                    if explicit_method.is_none() {
                        explicit_method = Some(Method::new("HEAD"));
                    }
                }
                'k' | 'L' | 'i' | 's' | 'S' | 'v' | 'f' | 'N' | '4' | '6' => {}
                'm' | 'o' | 'x' | 'e' | 'E' | 'c' | 'D' | 'w' => {
                    let flag_name = format!("-{ch}");
                    let _ = take_short_arg(rest, &tokens, &mut idx, &flag_name)?;
                    break;
                }
                _ => {}
            }
        }
    }

    let raw_url = url.ok_or_else(|| ImportError::parse(None, None, "missing URL in curl command"))?;
    let (clean_url, mut query) = split_url_and_query(&raw_url);

    let method = if force_get {
        Method::new("GET")
    } else if let Some(m) = explicit_method {
        m
    } else if !data_chunks.is_empty() || !multipart_parts.is_empty() {
        Method::new("POST")
    } else {
        Method::new("GET")
    };

    let body = if force_get {
        for (is_urlencode, chunk) in data_chunks {
            append_query_pairs_from_data(&chunk, is_urlencode, &mut query);
        }
        Body::None
    } else if !multipart_parts.is_empty() {
        Body::Multipart {
            parts: multipart_parts,
        }
    } else if !data_chunks.is_empty() {
        let has_urlencode = data_chunks.iter().any(|(is_enc, _)| *is_enc);
        let content_type = find_content_type(&headers).map(|s| s.to_ascii_lowercase());
        let is_form_ct = content_type
            .as_deref()
            .is_some_and(|ct| ct.contains("application/x-www-form-urlencoded"));

        if has_urlencode || is_form_ct {
            let mut parts = Vec::new();
            for (is_urlencode, chunk) in data_chunks {
                if is_urlencode {
                    if let Some((k, v)) = chunk.split_once('=') {
                        parts.push(FormPart::text(k, v));
                    } else {
                        parts.push(FormPart::text("", chunk));
                    }
                } else {
                    for pair in chunk.split('&').filter(|p| !p.is_empty()) {
                        let (k, v) = split_query_pair(pair, true);
                        parts.push(FormPart::text(k, v));
                    }
                }
            }
            Body::FormUrlEncoded { parts }
        } else {
            let content = data_chunks
                .into_iter()
                .map(|(_, chunk)| chunk)
                .collect::<Vec<_>>()
                .join("&");
            let language = detect_raw_language(content_type.as_deref(), &content);
            Body::Raw { language, content }
        }
    } else {
        Body::None
    };

    let name = derive_request_name(&method, &clean_url);
    let mut request = Request::new(name, method, clean_url);
    request.query = query;
    request.headers = headers;
    request.body = body;
    request.auth = auth;

    Ok(request)
}

pub fn to_curl(request: &Request) -> String {
    let full_url = build_full_url(request);
    let mut lines = vec![format!(
        "curl -X {} {}",
        request.method.as_str(),
        shell_quote(&full_url)
    )];

    match &request.auth {
        Auth::Bearer { token } => {
            if !has_enabled_header(&request.headers, "authorization") {
                lines.push(format!(
                    "-H {}",
                    shell_quote(&format!("Authorization: Bearer {token}"))
                ));
            }
        }
        Auth::Basic { username, password } => {
            lines.push(format!("-u {}", shell_quote(&format!("{username}:{password}"))));
        }
        Auth::ApiKey {
            key,
            value,
            placement: ApiKeyPlacement::Header,
        } => {
            if !key.is_empty() && !has_enabled_header(&request.headers, key) {
                lines.push(format!("-H {}", shell_quote(&format!("{key}: {value}"))));
            }
        }
        _ => {}
    }

    for header in request.headers.iter().filter(|h| h.enabled) {
        if !header.name.is_empty() {
            lines.push(format!(
                "-H {}",
                shell_quote(&format!("{}: {}", header.name, header.value))
            ));
        }
    }

    match &request.body {
        Body::None => {}
        Body::Raw { language, content } => {
            if !has_enabled_header(&request.headers, "content-type") {
                if let Some(ct) = raw_language_content_type(*language) {
                    if !content.is_empty() || *language != RawLanguage::Text {
                        lines.push(format!("-H {}", shell_quote(&format!("Content-Type: {ct}"))));
                    }
                }
            }
            if !content.is_empty() {
                lines.push(format!("-d {}", shell_quote(content)));
            }
        }
        Body::Graphql { query, variables } => {
            let mut obj = serde_json::Map::new();
            obj.insert("query".to_string(), serde_json::Value::String(query.clone()));
            if let Some(raw_vars) = variables {
                let trimmed = raw_vars.trim();
                if !trimmed.is_empty() {
                    let val = serde_json::from_str::<serde_json::Value>(trimmed)
                        .unwrap_or_else(|_| serde_json::Value::String(raw_vars.clone()));
                    obj.insert("variables".to_string(), val);
                }
            }
            if !has_enabled_header(&request.headers, "content-type") {
                lines.push(format!("-H {}", shell_quote("Content-Type: application/json")));
            }
            let encoded = serde_json::Value::Object(obj).to_string();
            lines.push(format!("-d {}", shell_quote(&encoded)));
        }
        Body::FormUrlEncoded { parts } => {
            for part in parts.iter().filter(|p| p.enabled) {
                let item = if part.name.is_empty() {
                    part.value.clone()
                } else {
                    format!("{}={}", part.name, part.value)
                };
                lines.push(format!("--data-urlencode {}", shell_quote(&item)));
            }
        }
        Body::Multipart { parts } => {
            for part in parts.iter().filter(|p| p.enabled) {
                let mut spec = match part.kind {
                    FormPartKind::Text => format!("{}={}", part.name, part.value),
                    FormPartKind::File => format!("{}=@{}", part.name, part.value),
                };
                if let Some(ct) = &part.content_type {
                    if !ct.is_empty() {
                        spec.push_str(&format!(";type={ct}"));
                    }
                }
                lines.push(format!("-F {}", shell_quote(&spec)));
            }
        }
        Body::File { parts } => {
            if let Some(part) = parts.iter().find(|p| p.enabled) {
                if let Some(ct) = &part.content_type {
                    if !ct.is_empty() && !has_enabled_header(&request.headers, "content-type") {
                        lines.push(format!("-H {}", shell_quote(&format!("Content-Type: {ct}"))));
                    }
                }
                lines.push(format!(
                    "--data-binary {}",
                    shell_quote(&format!("@{}", part.value))
                ));
            }
        }
    }

    lines.join(" \\\n  ")
}

fn tokenize_shell(input: &str) -> Result<Vec<String>, ImportError> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_ascii_whitespace() {
            if in_token {
                tokens.push(std::mem::take(&mut current));
                in_token = false;
            }
            i += 1;
            continue;
        }

        // Line continuation outside quotes: \<CR>?<LF>
        if ch == '\\' {
            if i + 1 < chars.len() && chars[i + 1] == '\n' {
                i += 2;
                continue;
            }
            if i + 2 < chars.len() && chars[i + 1] == '\r' && chars[i + 2] == '\n' {
                i += 3;
                continue;
            }
            in_token = true;
            if i + 1 < chars.len() {
                current.push(chars[i + 1]);
                i += 2;
            } else {
                current.push('\\');
                i += 1;
            }
            continue;
        }

        if ch == '\'' {
            in_token = true;
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '\'' {
                    i += 1;
                    closed = true;
                    break;
                }
                current.push(chars[i]);
                i += 1;
            }
            if !closed {
                return Err(ImportError::parse(None, None, "unterminated single quote"));
            }
            continue;
        }

        if ch == '"' {
            in_token = true;
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                let dch = chars[i];
                if dch == '"' {
                    i += 1;
                    closed = true;
                    break;
                }
                if dch == '\\' && i + 1 < chars.len() {
                    let next = chars[i + 1];
                    if next == '\n' {
                        i += 2;
                        continue;
                    }
                    if next == '\r' && i + 2 < chars.len() && chars[i + 2] == '\n' {
                        i += 3;
                        continue;
                    }
                    if matches!(next, '"' | '\\' | '$' | '`') {
                        current.push(next);
                        i += 2;
                        continue;
                    }
                }
                current.push(dch);
                i += 1;
            }
            if !closed {
                return Err(ImportError::parse(None, None, "unterminated double quote"));
            }
            continue;
        }

        if ch == '$' && i + 1 < chars.len() && chars[i + 1] == '\'' {
            in_token = true;
            i += 2;
            let mut closed = false;
            while i < chars.len() {
                let sch = chars[i];
                if sch == '\'' {
                    i += 1;
                    closed = true;
                    break;
                }
                if sch == '\\' && i + 1 < chars.len() {
                    let esc = chars[i + 1];
                    i += 2;
                    match esc {
                        'n' => current.push('\n'),
                        'r' => current.push('\r'),
                        't' => current.push('\t'),
                        '\\' => current.push('\\'),
                        '\'' => current.push('\''),
                        '"' => current.push('"'),
                        'a' => current.push('\x07'),
                        'b' => current.push('\x08'),
                        'f' => current.push('\x0c'),
                        'v' => current.push('\x0b'),
                        '0' => current.push('\0'),
                        'x' => {
                            let code = parse_hex_escape(&chars, &mut i, 2);
                            if let Some(val) = code.and_then(char::from_u32) {
                                current.push(val);
                            }
                        }
                        'u' => {
                            let code = parse_hex_escape(&chars, &mut i, 4);
                            if let Some(val) = code.and_then(char::from_u32) {
                                current.push(val);
                            }
                        }
                        other => {
                            current.push('\\');
                            current.push(other);
                        }
                    }
                    continue;
                }
                current.push(sch);
                i += 1;
            }
            if !closed {
                return Err(ImportError::parse(None, None, "unterminated $'...' quote"));
            }
            continue;
        }

        in_token = true;
        current.push(ch);
        i += 1;
    }

    if in_token {
        tokens.push(current);
    }

    Ok(tokens)
}

fn parse_hex_escape(chars: &[char], idx: &mut usize, max_digits: usize) -> Option<u32> {
    let mut val = 0u32;
    let mut count = 0usize;
    while count < max_digits && *idx < chars.len() {
        if let Some(digit) = chars[*idx].to_digit(16) {
            val = (val << 4) | digit;
            *idx += 1;
            count += 1;
        } else {
            break;
        }
    }
    if count > 0 {
        Some(val)
    } else {
        None
    }
}

fn take_arg(
    attached: Option<String>,
    tokens: &[String],
    idx: &mut usize,
    flag: &str,
) -> Result<String, ImportError> {
    if let Some(val) = attached {
        return Ok(val);
    }
    if *idx < tokens.len() {
        let val = tokens[*idx].clone();
        *idx += 1;
        return Ok(val);
    }
    Err(ImportError::parse(
        None,
        None,
        format!("missing value for flag `{flag}`"),
    ))
}

fn take_short_arg(
    rest: &str,
    tokens: &[String],
    idx: &mut usize,
    flag: &str,
) -> Result<String, ImportError> {
    if !rest.is_empty() {
        return Ok(rest.to_string());
    }
    take_arg(None, tokens, idx, flag)
}

fn apply_header_arg(raw: &str, headers: &mut Vec<KeyValue>, auth: &mut Auth) {
    let Some((raw_name, raw_val)) = raw.split_once(':') else {
        return;
    };
    let name = raw_name.trim();
    let val = raw_val.trim();
    if name.is_empty() {
        return;
    }
    if name.eq_ignore_ascii_case("authorization")
        && val.len() >= 7
        && val[..7].eq_ignore_ascii_case("bearer ")
        && matches!(auth, Auth::None)
    {
        *auth = Auth::Bearer {
            token: val[7..].trim().to_string(),
        };
        return;
    }
    headers.push(KeyValue::new(name, val));
}

fn parse_basic_user(raw: &str) -> Auth {
    match raw.split_once(':') {
        Some((user, pass)) => Auth::Basic {
            username: user.to_string(),
            password: pass.to_string(),
        },
        None => Auth::Basic {
            username: raw.to_string(),
            password: String::new(),
        },
    }
}

fn parse_form_part(raw: &str, allow_file_prefix: bool) -> Option<FormPart> {
    let (raw_name, raw_val) = raw.split_once('=')?;
    let name = raw_name.trim();
    let (val_part, content_type) = split_form_type(raw_val);

    let mut part = if allow_file_prefix && val_part.starts_with('@') {
        let file_path = val_part[1..].trim_matches('"');
        FormPart::file(name, file_path)
    } else {
        FormPart::text(name, val_part)
    };
    part.content_type = content_type;
    Some(part)
}

fn split_form_type(raw_val: &str) -> (&str, Option<String>) {
    let lower = raw_val.to_ascii_lowercase();
    if let Some(pos) = lower.rfind(";type=") {
        let value = &raw_val[..pos];
        let ct = raw_val[pos + 6..].trim();
        let ct_opt = if ct.is_empty() {
            None
        } else {
            Some(ct.to_string())
        };
        return (value, ct_opt);
    }
    (raw_val, None)
}

fn split_url_and_query(raw_url: &str) -> (String, Vec<KeyValue>) {
    let without_fragment = raw_url.split('#').next().unwrap_or(raw_url);
    let Some((base, query_str)) = without_fragment.split_once('?') else {
        return (raw_url.to_string(), Vec::new());
    };
    let mut query = Vec::new();
    for pair in query_str.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = split_query_pair(pair, false);
        query.push(KeyValue::new(k, v));
    }
    (base.to_string(), query)
}

fn append_query_pairs_from_data(chunk: &str, is_urlencode: bool, query: &mut Vec<KeyValue>) {
    if is_urlencode {
        if let Some((k, v)) = chunk.split_once('=') {
            query.push(KeyValue::new(k, v));
        } else if !chunk.is_empty() {
            query.push(KeyValue::new(chunk, ""));
        }
        return;
    }
    for pair in chunk.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = split_query_pair(pair, true);
        query.push(KeyValue::new(k, v));
    }
}

fn split_query_pair(pair: &str, plus_as_space: bool) -> (String, String) {
    match pair.split_once('=') {
        Some((k, v)) => (
            percent_decode(k, plus_as_space),
            percent_decode(v, plus_as_space),
        ),
        None => (percent_decode(pair, plus_as_space), String::new()),
    }
}

fn percent_decode(input: &str, plus_as_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        if plus_as_space && bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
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

fn find_content_type(headers: &[KeyValue]) -> Option<&str> {
    headers
        .iter()
        .rev()
        .find(|h| h.enabled && h.name.eq_ignore_ascii_case("content-type"))
        .map(|h| h.value.as_str())
}

fn detect_raw_language(content_type: Option<&str>, content: &str) -> RawLanguage {
    if let Some(ct) = content_type {
        if ct.contains("json") {
            return RawLanguage::Json;
        }
        if ct.contains("xml") {
            return RawLanguage::Xml;
        }
        if ct.contains("html") {
            return RawLanguage::Html;
        }
        if ct.contains("javascript") {
            return RawLanguage::Javascript;
        }
        if ct.contains("sparql") {
            return RawLanguage::Sparql;
        }
    }
    let trimmed = content.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        RawLanguage::Json
    } else {
        RawLanguage::Text
    }
}

fn derive_request_name(method: &Method, url: &str) -> String {
    let path = if let Some(after_scheme) = url.split("://").nth(1) {
        match after_scheme.find('/') {
            Some(pos) => &after_scheme[pos..],
            None => "/",
        }
    } else if url.starts_with('/') {
        url
    } else if let Some(pos) = url.find('/') {
        &url[pos..]
    } else {
        "/"
    };
    let clean_path = if path.is_empty() { "/" } else { path };
    format!("{} {}", method.as_str(), clean_path)
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn has_enabled_header(headers: &[KeyValue], target: &str) -> bool {
    headers
        .iter()
        .any(|h| h.enabled && h.name.eq_ignore_ascii_case(target))
}

fn raw_language_content_type(lang: RawLanguage) -> Option<&'static str> {
    match lang {
        RawLanguage::Json => Some("application/json"),
        RawLanguage::Xml => Some("application/xml"),
        RawLanguage::Html => Some("text/html"),
        RawLanguage::Javascript => Some("application/javascript"),
        RawLanguage::Sparql => Some("application/sparql-query"),
        RawLanguage::Text => None,
    }
}

fn build_full_url(request: &Request) -> String {
    let mut url = substitute_non_empty_path_params(&request.url, &request.path_params);

    let mut extra_params: Vec<(String, String)> = request
        .query
        .iter()
        .filter(|q| q.enabled && (!q.name.is_empty() || !q.value.is_empty()))
        .map(|q| (q.name.clone(), q.value.clone()))
        .collect();

    if let Auth::ApiKey {
        key,
        value,
        placement: ApiKeyPlacement::Query,
    } = &request.auth
    {
        if !key.is_empty() {
            extra_params.push((key.clone(), value.clone()));
        }
    }

    if !extra_params.is_empty() {
        let sep = if url.contains('?') {
            if url.ends_with('?') || url.ends_with('&') {
                ""
            } else {
                "&"
            }
        } else {
            "?"
        };
        url.push_str(sep);
        let encoded_pairs: Vec<String> = extra_params
            .into_iter()
            .map(|(k, v)| {
                let ek = encode_query_component(&k);
                let ev = encode_query_component(&v);
                if ev.is_empty() && !k.is_empty() {
                    format!("{ek}=")
                } else {
                    format!("{ek}={ev}")
                }
            })
            .collect();
        url.push_str(&encoded_pairs.join("&"));
    }

    url
}

fn substitute_non_empty_path_params(url: &str, path_params: &[KeyValue]) -> String {
    if path_params.is_empty() {
        return url.to_string();
    }
    let path_start = if let Some(scheme_end) = url.find("://") {
        let after = scheme_end + 3;
        url[after..]
            .find(['/', '?', '#'])
            .map(|off| after + off)
            .unwrap_or(url.len())
    } else {
        0
    };
    let path_end = url[path_start..]
        .find(['?', '#'])
        .map(|off| path_start + off)
        .unwrap_or(url.len());
    if path_start >= path_end {
        return url.to_string();
    }

    let prefix = &url[..path_start];
    let path = &url[path_start..path_end];
    let suffix = &url[path_end..];

    let mut replaced = String::with_capacity(path.len());
    for (idx, segment) in path.split('/').enumerate() {
        if idx > 0 {
            replaced.push('/');
        }
        let param_name = segment
            .strip_prefix(':')
            .filter(|n| !n.is_empty() && !n.chars().all(|c| c.is_ascii_digit()))
            .or_else(|| {
                if !segment.starts_with("{{") && !segment.ends_with("}}") {
                    segment
                        .strip_prefix('{')
                        .and_then(|s| s.strip_suffix('}'))
                        .filter(|n| !n.is_empty())
                } else {
                    None
                }
            });

        if let Some(name) = param_name {
            if let Some(found) = path_params
                .iter()
                .find(|p| p.enabled && p.name == name && !p.value.is_empty())
            {
                replaced.push_str(&found.value);
                continue;
            }
        }
        replaced.push_str(segment);
    }

    format!("{prefix}{replaced}{suffix}")
}

fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'.'
            | b'_'
            | b'~'
            | b'{'
            | b'}' => out.push(byte as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{parse_curl, to_curl};
    use cottonapi_core::{
        ApiKeyPlacement, Auth, Body, FormPart, FormPartKind, KeyValue, Method, RawLanguage, Request,
    };

    #[test]
    fn rejects_empty_and_non_curl_commands() {
        assert!(parse_curl("").is_err());
        assert!(parse_curl("   \n\t  ").is_err());
        assert!(parse_curl("wget https://example.com").is_err());
        assert!(parse_curl("curl 'https://example.com").is_err());
        assert!(parse_curl("curl -X GET").is_err());
    }

    #[test]
    fn parses_multiline_curl_with_json_and_bearer_auth() {
        let input = r#"curl -X POST \
  'https://api.example.com/v1/users?role=admin&active=true' \
  -H 'Content-Type: application/json' \
  -H "Authorization: Bearer tok_\"123\"" \
  -A 'CottonAPI/1.0' \
  -b 'sid=abc' \
  --compressed -k -L -s -v \
  -d '{"name":"ada","age":36}'"#;

        let req = parse_curl(input).expect("parse curl");
        assert_eq!(req.method, Method::new("POST"));
        assert_eq!(req.url, "https://api.example.com/v1/users");
        assert_eq!(req.name, "POST /v1/users");
        assert_eq!(req.query.len(), 2);
        assert_eq!(req.query[0].name, "role");
        assert_eq!(req.query[0].value, "admin");
        assert_eq!(req.query[1].name, "active");
        assert_eq!(req.query[1].value, "true");
        assert_eq!(
            req.auth,
            Auth::Bearer {
                token: "tok_\"123\"".into()
            }
        );
        assert_eq!(req.headers.len(), 3);
        assert!(matches!(
            req.body,
            Body::Raw {
                language: RawLanguage::Json,
                ref content
            } if content == r#"{"name":"ada","age":36}"#
        ));
    }

    #[test]
    fn parses_crlf_continuations_and_ansi_c_quotes() {
        let input = "curl --request=PUT \\\r\n  --url https://api.dev/items/1 \\\r\n  -d $'line1\\nline2\\t\\x21'";
        let req = parse_curl(input).expect("parse");
        assert_eq!(req.method, Method::new("PUT"));
        assert_eq!(req.url, "https://api.dev/items/1");
        assert_eq!(
            req.body,
            Body::Raw {
                language: RawLanguage::Text,
                content: "line1\nline2\t!".into(),
            }
        );
    }

    #[test]
    fn defaults_to_post_for_data_and_handles_get_flag() {
        let post_req = parse_curl(r#"curl https://api.dev/echo -d '{"ok":true}'"#).expect("post");
        assert_eq!(post_req.method, Method::new("POST"));
        assert!(matches!(
            post_req.body,
            Body::Raw {
                language: RawLanguage::Json,
                ..
            }
        ));

        let get_req =
            parse_curl("curl -G https://api.dev/search -d 'q=rust lang' -d page=2").expect("get");
        assert_eq!(get_req.method, Method::new("GET"));
        assert_eq!(get_req.body, Body::None);
        assert_eq!(get_req.query.len(), 2);
        assert_eq!(get_req.query[0].name, "q");
        assert_eq!(get_req.query[0].value, "rust lang");
        assert_eq!(get_req.query[1].name, "page");
        assert_eq!(get_req.query[1].value, "2");
    }

    #[test]
    fn parses_multipart_urlencoded_and_basic_auth() {
        let mp = parse_curl(
            "curl -u alice:s3cr3t -F 'title=hello' -F 'doc=@/tmp/a.pdf;type=application/pdf' https://api.dev/up",
        )
        .expect("multipart");
        assert_eq!(mp.method, Method::new("POST"));
        assert_eq!(
            mp.auth,
            Auth::Basic {
                username: "alice".into(),
                password: "s3cr3t".into()
            }
        );
        let Body::Multipart { parts } = mp.body else {
            panic!("expected multipart");
        };
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].kind, FormPartKind::Text);
        assert_eq!(parts[0].value, "hello");
        assert_eq!(parts[1].kind, FormPartKind::File);
        assert_eq!(parts[1].value, "/tmp/a.pdf");
        assert_eq!(parts[1].content_type.as_deref(), Some("application/pdf"));

        let enc = parse_curl(
            "curl --data-urlencode 'msg=a & b' --data-urlencode 'n=1' https://api.dev/form",
        )
        .expect("urlencoded");
        let Body::FormUrlEncoded { parts } = enc.body else {
            panic!("expected form urlencoded");
        };
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].name, "msg");
        assert_eq!(parts[0].value, "a & b");
    }

    #[test]
    fn to_curl_escapes_quotes_and_round_trips() {
        let mut req = Request::new("Create", Method::new("POST"), "https://api.dev/users/:id");
        req.path_params = vec![KeyValue::new("id", "42")];
        req.query = vec![
            KeyValue::new("filter", "a'b"),
            KeyValue {
                name: "ignored".into(),
                value: "1".into(),
                enabled: false,
                description: None,
            },
        ];
        req.headers = vec![KeyValue::new("X-Note", "it's ok")];
        req.auth = Auth::Bearer {
            token: "sec'ret".into(),
        };
        req.body = Body::raw(RawLanguage::Json, r#"{"say":"hi"}"#);

        let rendered = to_curl(&req);
        assert!(rendered.contains("https://api.dev/users/42?filter=a%27b"));
        assert!(!rendered.contains("ignored"));
        assert!(rendered.contains("Authorization: Bearer sec'\\''ret"));
        assert!(rendered.contains("X-Note: it'\\''s ok"));
        assert!(rendered.contains("Content-Type: application/json"));

        let reparsed = parse_curl(&rendered).expect("reparse");
        assert_eq!(reparsed.method, Method::new("POST"));
        assert_eq!(reparsed.url, "https://api.dev/users/42");
        assert_eq!(reparsed.query, vec![KeyValue::new("filter", "a'b")]);
        assert_eq!(
            reparsed.auth,
            Auth::Bearer {
                token: "sec'ret".into()
            }
        );
        assert_eq!(
            reparsed.body,
            Body::raw(RawLanguage::Json, r#"{"say":"hi"}"#)
        );
    }

    #[test]
    fn to_curl_handles_api_key_graphql_multipart_and_file() {
        let mut req = Request::new("GQL", Method::new("POST"), "https://api.dev/gql");
        req.auth = Auth::ApiKey {
            key: "api_key".into(),
            value: "k123".into(),
            placement: ApiKeyPlacement::Query,
        };
        req.body = Body::Graphql {
            query: "{ me { id } }".into(),
            variables: Some(r#"{"x":1}"#.into()),
        };
        let cmd = to_curl(&req);
        assert!(cmd.contains("https://api.dev/gql?api_key=k123"));
        assert!(cmd.contains("Content-Type: application/json"));
        assert!(cmd.contains(r#""query":"{ me { id } }""#));

        let mut file_req = Request::new("Bin", Method::new("PUT"), "https://api.dev/bin");
        let mut part = FormPart::file("bin", "/tmp/data.bin");
        part.content_type = Some("application/octet-stream".into());
        file_req.body = Body::File { parts: vec![part] };
        let file_cmd = to_curl(&file_req);
        assert!(file_cmd.contains("--data-binary '@/tmp/data.bin'"));
        assert!(file_cmd.contains("Content-Type: application/octet-stream"));
    }

    #[test]
    fn looks_like_curl_and_parses_prompt_and_json_flag() {
        assert!(super::looks_like_curl("curl https://api.dev/ping"));
        assert!(super::looks_like_curl("  $ curl -X POST https://api.dev/items"));
        assert!(super::looks_like_curl("CURL.EXE --url https://api.dev/items"));
        assert!(!super::looks_like_curl("curl"));
        assert!(!super::looks_like_curl("https://curl.se/docs"));
        assert!(!super::looks_like_curl(""));

        let req = parse_curl(r#"$ curl https://api.dev/items --json '{"name":"demo"}'"#)
            .expect("parse prompt and --json");
        assert_eq!(req.method.as_str(), "POST");
        assert_eq!(req.url, "https://api.dev/items");
        assert!(req
            .headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("content-type") && h.value == "application/json"));
        assert!(req
            .headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("accept") && h.value == "application/json"));
        assert_eq!(
            req.body,
            Body::raw(RawLanguage::Json, r#"{"name":"demo"}"#)
        );
    }
}
