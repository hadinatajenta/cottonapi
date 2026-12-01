use crate::{AssertionResult, ExecutionContext, ResponseData, ScriptLog};
use cottonapi_core::{Body, KeyValue, Method, RawLanguage, Request};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScriptPhase {
    PreRequest,
    PostResponse,
}

impl ScriptPhase {
    fn as_str(self) -> &'static str {
        match self {
            Self::PreRequest => "pre",
            Self::PostResponse => "post",
        }
    }
}

#[derive(Serialize)]
struct ScriptInput<'a> {
    phase: &'static str,
    scripts: &'a [(String, String)],
    request: ScriptRequestInput,
    variables: &'a BTreeMap<String, String>,
    response: Option<ScriptResponseInput>,
}

#[derive(Serialize)]
struct ScriptRequestInput {
    url: String,
    method: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
}

#[derive(Serialize)]
struct ScriptResponseInput {
    status: u16,
    status_text: String,
    headers: Vec<(String, String)>,
    body: String,
    response_time_ms: u64,
}

#[derive(Deserialize)]
struct ScriptOutput {
    url: String,
    method: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
    body_changed: bool,
    env_updates: BTreeMap<String, String>,
    var_updates: BTreeMap<String, String>,
    logs: Vec<ScriptLog>,
    assertions: Vec<AssertionResult>,
    warnings: Vec<String>,
}

pub fn find_node_binary() -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("node");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    for candidate in ["/opt/homebrew/bin/node", "/usr/local/bin/node"] {
        let path = Path::new(candidate);
        if path.is_file() {
            return Some(path.to_path_buf());
        }
    }

    if let Some(home) = std::env::var_os("HOME") {
        let home_path = PathBuf::from(home);
        for rel in [".volta/bin/node", ".asdf/shims/node"] {
            let candidate = home_path.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        let nvm_dir = home_path.join(".nvm").join("versions").join("node");
        if let Ok(entries) = std::fs::read_dir(nvm_dir) {
            let mut candidates: Vec<PathBuf> = entries
                .filter_map(|entry| entry.ok().map(|e| e.path().join("bin").join("node")))
                .filter(|path| path.is_file())
                .collect();
            candidates.sort();
            if let Some(latest) = candidates.pop() {
                return Some(latest);
            }
        }
    }

    None
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_scripts(
    phase: ScriptPhase,
    scripts: &[(String, String)],
    req: &mut Request,
    ctx: &mut ExecutionContext,
    response: Option<&ResponseData>,
    env_updates: &mut BTreeMap<String, String>,
    var_updates: &mut BTreeMap<String, String>,
    logs: &mut Vec<ScriptLog>,
    assertions: &mut Vec<AssertionResult>,
    warnings: &mut Vec<String>,
) {
    let active_scripts: Vec<(String, String)> = scripts
        .iter()
        .filter(|(_, code)| !code.trim().is_empty())
        .cloned()
        .collect();
    if active_scripts.is_empty() {
        return;
    }

    let Some(node_bin) = find_node_binary() else {
        warnings.push(String::from("Node.js runtime not found; skipped scripts"));
        return;
    };

    let mut merged_vars = ctx.variables.clone();
    for var in req.variables.iter().filter(|v| v.enabled) {
        merged_vars.insert(var.name.clone(), var.value.clone());
    }

    let req_body_text = match &req.body {
        Body::Raw { content, .. } => Some(content.clone()),
        Body::Graphql { query, .. } => Some(query.clone()),
        _ => None,
    };

    let req_headers: Vec<(String, String)> = req
        .headers
        .iter()
        .filter(|h| h.enabled && !h.name.trim().is_empty())
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect();

    let resp_input = response.map(|resp| ScriptResponseInput {
        status: resp.status,
        status_text: resp.status_text.clone(),
        headers: resp
            .headers
            .iter()
            .map(|h| (h.name.clone(), h.value.clone()))
            .collect(),
        body: resp.body_text(),
        response_time_ms: resp.elapsed_ms,
    });

    let input = ScriptInput {
        phase: phase.as_str(),
        scripts: &active_scripts,
        request: ScriptRequestInput {
            url: req.url.clone(),
            method: req.method.as_str().to_string(),
            headers: req_headers,
            body: req_body_text,
        },
        variables: &merged_vars,
        response: resp_input,
    };

    let Ok(payload) = serde_json::to_vec(&input) else {
        warnings.push(String::from("Failed to serialize script payload"));
        return;
    };

    let mut cmd = Command::new(&node_bin);
    cmd.arg("-e")
        .arg(NODE_RUNNER_JS)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            warnings.push(format!("Failed to launch Node.js script runner: {err}"));
            return;
        }
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&payload).await;
    }

    let output = match tokio::time::timeout(Duration::from_secs(5), child.wait_with_output()).await
    {
        Ok(Ok(out)) => out,
        Ok(Err(err)) => {
            warnings.push(format!("Script process failed: {err}"));
            return;
        }
        Err(_) => {
            warnings.push(String::from("Script execution timed out after 5s"));
            return;
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        warnings.push(if stderr.is_empty() {
            format!("Script runner exited with status {}", output.status)
        } else {
            format!("Script runner failed: {stderr}")
        });
        return;
    }

    let parsed: ScriptOutput = match serde_json::from_slice(&output.stdout) {
        Ok(out) => out,
        Err(err) => {
            warnings.push(format!("Invalid script runner output: {err}"));
            return;
        }
    };

    if phase == ScriptPhase::PreRequest {
        req.url = parsed.url;
        req.method = Method::new(parsed.method);

        let disabled_headers: Vec<KeyValue> =
            req.headers.iter().filter(|h| !h.enabled).cloned().collect();
        req.headers = parsed
            .headers
            .into_iter()
            .map(|(k, v)| KeyValue::new(k, v))
            .chain(disabled_headers)
            .collect();

        if parsed.body_changed {
            if let Some(next_body) = parsed.body {
                match &mut req.body {
                    Body::Raw { content, .. } => *content = next_body,
                    Body::Graphql { query, .. } => *query = next_body,
                    _ => req.body = Body::raw(RawLanguage::Json, next_body),
                }
            }
        }
    }

    for (k, v) in parsed.var_updates {
        ctx.variables.insert(k.clone(), v.clone());
        var_updates.insert(k, v);
    }
    for (k, v) in parsed.env_updates {
        ctx.variables.insert(k.clone(), v.clone());
        env_updates.insert(k, v);
    }

    logs.extend(parsed.logs);
    assertions.extend(parsed.assertions);
    warnings.extend(parsed.warnings);
}

const NODE_RUNNER_JS: &str = r#"
const fs = require('fs');
const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;

function deepEqual(a, b) {
  if (a === b) return true;
  if (a === null || b === null || typeof a !== 'object' || typeof b !== 'object') return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  for (const k of ka) {
    if (!Object.prototype.hasOwnProperty.call(b, k) || !deepEqual(a[k], b[k])) return false;
  }
  return true;
}

function makeExpect(actual) {
  let negated = false;
  const check = (cond, msg, negMsg) => {
    const passed = negated ? !cond : !!cond;
    if (!passed) {
      throw new Error(negated ? (negMsg || 'Expectation failed (negated)') : (msg || 'Expectation failed'));
    }
    return api;
  };
  const api = {
    get to() { return api; },
    get be() { return api; },
    get been() { return api; },
    get is() { return api; },
    get that() { return api; },
    get which() { return api; },
    get and() { return api; },
    get has() { return api; },
    get have() { return api; },
    get with() { return api; },
    get at() { return api; },
    get of() { return api; },
    get same() { return api; },
    get not() { negated = !negated; return api; },
    equal(expected) {
      return check(actual === expected, `Expected ${JSON.stringify(actual)} to equal ${JSON.stringify(expected)}`, `Expected value not to equal ${JSON.stringify(expected)}`);
    },
    equals(expected) { return api.equal(expected); },
    eq(expected) { return api.equal(expected); },
    eql(expected) {
      return check(deepEqual(actual, expected), `Expected deep equality with ${JSON.stringify(expected)}`, `Expected not to deep-equal ${JSON.stringify(expected)}`);
    },
    a(typeName) {
      const t = Array.isArray(actual) ? 'array' : (actual === null ? 'null' : typeof actual);
      return check(t === String(typeName).toLowerCase(), `Expected type ${typeName}, got ${t}`, `Expected type not to be ${typeName}`);
    },
    an(typeName) { return api.a(typeName); },
    include(item) {
      let ok = false;
      if (typeof actual === 'string') ok = actual.includes(String(item));
      else if (Array.isArray(actual)) ok = actual.includes(item);
      else if (actual && typeof actual === 'object') ok = Object.prototype.hasOwnProperty.call(actual, item);
      return check(ok, `Expected to include ${JSON.stringify(item)}`, `Expected not to include ${JSON.stringify(item)}`);
    },
    includes(item) { return api.include(item); },
    contain(item) { return api.include(item); },
    contains(item) { return api.include(item); },
    property(key, val) {
      const has = actual !== null && actual !== undefined && Object.prototype.hasOwnProperty.call(Object(actual), key);
      if (arguments.length >= 2) {
        return check(has && actual[key] === val, `Expected property ${key} to equal ${JSON.stringify(val)}`, `Expected property ${key} mismatch`);
      }
      return check(has, `Expected property "${key}" to exist`, `Expected property "${key}" not to exist`);
    },
    above(n) { return check(Number(actual) > Number(n), `Expected ${actual} > ${n}`, `Expected ${actual} <= ${n}`); },
    greaterThan(n) { return api.above(n); },
    gt(n) { return api.above(n); },
    below(n) { return check(Number(actual) < Number(n), `Expected ${actual} < ${n}`, `Expected ${actual} >= ${n}`); },
    lessThan(n) { return api.below(n); },
    lt(n) { return api.below(n); },
    lengthOf(n) {
      const len = actual && typeof actual.length === 'number' ? actual.length : -1;
      return check(len === n, `Expected length ${n}, got ${len}`, `Expected length not to be ${n}`);
    },
    get true() { return check(actual === true, `Expected ${JSON.stringify(actual)} to be true`, 'Expected value not to be true'); },
    get false() { return check(actual === false, `Expected ${JSON.stringify(actual)} to be false`, 'Expected value not to be false'); },
    get null() { return check(actual === null, `Expected ${JSON.stringify(actual)} to be null`, 'Expected value not to be null'); },
    get undefined() { return check(actual === undefined, `Expected value to be undefined`, 'Expected value not to be undefined'); },
    get exist() { return check(actual !== null && actual !== undefined, 'Expected value to exist', 'Expected value not to exist'); },
    get empty() {
      const len = typeof actual === 'string' || Array.isArray(actual) ? actual.length : (actual && typeof actual === 'object' ? Object.keys(actual).length : -1);
      return check(len === 0, 'Expected value to be empty', 'Expected value not to be empty');
    },
    get ok() { return check(Boolean(actual), 'Expected truthy value', 'Expected falsy value'); }
  };
  return api;
}

(async () => {
  const rawInput = fs.readFileSync(0, 'utf8');
  const input = JSON.parse(rawInput);

  const vars = Object.assign({}, input.variables || {});
  const envUpdates = {};
  const varUpdates = {};
  const logs = [];
  const assertions = [];
  const warnings = [];

  let reqUrl = input.request.url || '';
  let reqMethod = input.request.method || 'GET';
  let headers = (input.request.headers || []).map(([k, v]) => [String(k), String(v)]);
  let reqBody = input.request.body;
  let bodyChanged = false;

  const findHeaderIdx = (name) => headers.findIndex(([k]) => k.toLowerCase() === String(name).toLowerCase());
  const headersToObject = () => {
    const obj = {};
    for (const [k, v] of headers) obj[k] = v;
    return obj;
  };
  const setHeader = (name, val) => {
    const sName = String(name);
    const sVal = val === undefined || val === null ? '' : String(val);
    const idx = findHeaderIdx(sName);
    if (idx >= 0) headers[idx][1] = sVal;
    else headers.push([sName, sVal]);
  };

  const formatLogArgs = (args) => args.map((a) => {
    if (typeof a === 'string') return a;
    try { return JSON.stringify(a); } catch { return String(a); }
  }).join(' ');

  const bru = {
    getEnvVar(name) { return vars[String(name)]; },
    setEnvVar(name, val) {
      const k = String(name);
      const v = val === undefined || val === null ? '' : String(val);
      vars[k] = v;
      envUpdates[k] = v;
    },
    deleteEnvVar(name) { delete vars[String(name)]; delete envUpdates[String(name)]; },
    getVar(name) { return vars[String(name)]; },
    setVar(name, val) {
      const k = String(name);
      const v = val === undefined || val === null ? '' : String(val);
      vars[k] = v;
      varUpdates[k] = v;
    },
    deleteVar(name) { delete vars[String(name)]; delete varUpdates[String(name)]; }
  };

  const reqObj = {
    getUrl() { return reqUrl; },
    setUrl(u) { reqUrl = String(u); },
    getMethod() { return reqMethod; },
    setMethod(m) { reqMethod = String(m).toUpperCase(); },
    getHeader(name) {
      const idx = findHeaderIdx(name);
      return idx >= 0 ? headers[idx][1] : undefined;
    },
    getHeaders() { return headersToObject(); },
    setHeader(name, value) { setHeader(name, value); },
    setHeaders(map) {
      headers = [];
      if (map && typeof map === 'object') {
        for (const [k, v] of Object.entries(map)) setHeader(k, v);
      }
    },
    getBody() {
      if (typeof reqBody !== 'string') return reqBody;
      try { return JSON.parse(reqBody); } catch { return reqBody; }
    },
    setBody(next) {
      bodyChanged = true;
      if (typeof next === 'string') reqBody = next;
      else if (next === null || next === undefined) reqBody = '';
      else reqBody = JSON.stringify(next, null, 2);
    }
  };

  let resObj = null;
  let pmResObj = null;
  if (input.response) {
    const rawBody = input.response.body || '';
    let parsedBody = rawBody;
    try { parsedBody = JSON.parse(rawBody); } catch {}
    const rHeaders = {};
    for (const [k, v] of (input.response.headers || [])) {
      rHeaders[String(k).toLowerCase()] = String(v);
    }
    resObj = {
      status: input.response.status,
      statusText: input.response.status_text || '',
      body: parsedBody,
      headers: rHeaders,
      responseTime: input.response.response_time_ms || 0,
      getStatus() { return input.response.status; },
      getStatusText() { return input.response.status_text || ''; },
      getBody() { return parsedBody; },
      getHeader(name) { return rHeaders[String(name).toLowerCase()]; },
      getHeaders() { return Object.assign({}, rHeaders); },
      getResponseTime() { return input.response.response_time_ms || 0; }
    };
    pmResObj = {
      code: input.response.status,
      status: input.response.status_text || String(input.response.status),
      responseTime: input.response.response_time_ms || 0,
      text() { return rawBody; },
      json() {
        if (typeof parsedBody === 'object' && parsedBody !== null) return parsedBody;
        return JSON.parse(rawBody);
      },
      headers: {
        get(name) { return rHeaders[String(name).toLowerCase()]; }
      }
    };
  }

  const runTest = (name, fn) => {
    const testName = String(name || 'Unnamed test');
    try {
      fn();
      assertions.push({
        expression: `script: ${testName}`,
        expected: 'pass',
        actual: 'passed',
        passed: true,
        message: null
      });
    } catch (err) {
      assertions.push({
        expression: `script: ${testName}`,
        expected: 'pass',
        actual: String(err && err.message ? err.message : err),
        passed: false,
        message: err && err.stack ? String(err.stack) : String(err)
      });
    }
  };

  const pm = {
    environment: {
      get: (k) => bru.getEnvVar(k),
      set: (k, v) => bru.setEnvVar(k, v),
      unset: (k) => bru.deleteEnvVar(k),
      has: (k) => Object.prototype.hasOwnProperty.call(vars, String(k))
    },
    variables: {
      get: (k) => bru.getVar(k),
      set: (k, v) => bru.setVar(k, v)
    },
    collectionVariables: {
      get: (k) => bru.getVar(k),
      set: (k, v) => bru.setVar(k, v)
    },
    request: {
      get url() { return reqUrl; },
      set url(v) { reqUrl = String(v); },
      get method() { return reqMethod; },
      set method(v) { reqMethod = String(v).toUpperCase(); },
      headers: {
        add(h) { if (h && h.key) setHeader(h.key, h.value); },
        upsert(h) { if (h && h.key) setHeader(h.key, h.value); },
        get(name) { return reqObj.getHeader(name); }
      }
    },
    response: pmResObj,
    test: runTest,
    expect: makeExpect
  };

  for (const [scope, code] of (input.scripts || [])) {
    const scopedConsole = {
      log: (...a) => logs.push({ level: 'info', scope, message: formatLogArgs(a) }),
      info: (...a) => logs.push({ level: 'info', scope, message: formatLogArgs(a) }),
      warn: (...a) => logs.push({ level: 'warn', scope, message: formatLogArgs(a) }),
      error: (...a) => logs.push({ level: 'error', scope, message: formatLogArgs(a) })
    };
    try {
      const fn = new AsyncFunction(
        'bru', 'pm', 'req', 'res', 'console', 'test', 'expect',
        'require', 'Buffer', 'URL', 'URLSearchParams', 'btoa', 'atob',
        code
      );
      await fn(
        bru, pm, reqObj, resObj, scopedConsole, runTest, makeExpect,
        require, Buffer, URL, URLSearchParams,
        typeof btoa === 'function' ? btoa : (s) => Buffer.from(s, 'binary').toString('base64'),
        typeof atob === 'function' ? atob : (s) => Buffer.from(s, 'base64').toString('binary')
      );
    } catch (err) {
      const msg = String(err && err.message ? err.message : err);
      logs.push({ level: 'error', scope, message: msg });
      warnings.push(`[${scope}] script error: ${msg}`);
    }
  }

  process.stdout.write(JSON.stringify({
    url: reqUrl,
    method: reqMethod,
    headers,
    body: typeof reqBody === 'string' ? reqBody : null,
    body_changed: bodyChanged,
    env_updates: envUpdates,
    var_updates: varUpdates,
    logs,
    assertions,
    warnings
  }));
})();
"#;
