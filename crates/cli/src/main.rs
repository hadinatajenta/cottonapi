use cottonapi_core::{Auth, Body, Collection, KeyValue, Method, RawLanguage, Request};
use cottonapi_discovery::{discover_with_stats, DiscoveryOptions};
use cottonapi_engine::{ExecutionContext, HttpEngine, RunOptions, StreamEvent};
use cottonapi_import::{detect, export_har, import_path, ImportReport};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
cottonapi 0.1.0
API testing, import, discovery, and execution CLI.

USAGE:
  cottonapi import <path> [--out <file.json>] [--json] [--quiet]
  cottonapi scan <dir> [--out <file.json>] [--json] [--quiet]
  cottonapi detect <path>
  cottonapi send <method> <url> [-H \"Key: Value\"]... [-d <body>] [--bearer <token>] [--basic <user:pass>] [--stream] [--timeout <ms>] [--include]
  cottonapi run <path> [--env <name>] [--filter <text>] [--json] [--bail] [--timeout <ms>]
  cottonapi export <path> --format <har|json> [--out <file>]
  cottonapi --help

ARGS:
  <path>          Bruno collection, .bru request, Postman JSON, HAR archive, or project directory
  <dir>           project folder or folder of repositories to scan for routes

OPTIONS:
  --out <file>    write output to a file
  --json          print JSON output to stdout
  --quiet         print only errors
";

#[derive(Debug, PartialEq, Eq)]
struct SendArgs {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
    bearer: Option<String>,
    basic: Option<(String, String)>,
    stream: bool,
    timeout_ms: Option<u64>,
    include: bool,
}

#[derive(Debug, PartialEq, Eq)]
struct RunArgs {
    path: PathBuf,
    env: Option<String>,
    filter: Option<String>,
    json: bool,
    bail: bool,
    timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportFormat {
    Har,
    Json,
}

#[derive(Debug, PartialEq, Eq)]
struct ExportArgs {
    path: PathBuf,
    format: ExportFormat,
    out: Option<PathBuf>,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("import") => run_import(&args[1..]),
        Some("scan") => run_scan(&args[1..]),
        Some("detect") => run_detect(&args[1..]),
        Some("send") => run_send(&args[1..]),
        Some("run") => run_collection_cmd(&args[1..]),
        Some("export") => run_export(&args[1..]),
        Some("--help") | Some("-h") | Some("help") | None => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown command `{other}`");
            eprint!("\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}

fn parse_send_args(args: &[String]) -> Result<SendArgs, String> {
    let mut positional: Vec<String> = Vec::new();
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut body: Option<String> = None;
    let mut bearer: Option<String> = None;
    let mut basic: Option<(String, String)> = None;
    let mut stream = false;
    let mut timeout_ms: Option<u64> = None;
    let mut include = false;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "-H" | "--header" => {
                index += 1;
                let raw = args
                    .get(index)
                    .ok_or_else(|| "-H needs \"Key: Value\"".to_string())?;
                let (k, v) = raw
                    .split_once(':')
                    .ok_or_else(|| format!("invalid header `{raw}` (expected \"Key: Value\")"))?;
                headers.push((k.trim().to_string(), v.trim().to_string()));
            }
            "-d" | "--data" => {
                index += 1;
                let raw = args
                    .get(index)
                    .ok_or_else(|| "-d needs a body value".to_string())?;
                body = Some(raw.clone());
            }
            "--bearer" => {
                index += 1;
                let tok = args
                    .get(index)
                    .ok_or_else(|| "--bearer needs a token".to_string())?;
                bearer = Some(tok.clone());
            }
            "--basic" => {
                index += 1;
                let creds = args
                    .get(index)
                    .ok_or_else(|| "--basic needs <user:pass>".to_string())?;
                let (u, p) = creds.split_once(':').unwrap_or((creds.as_str(), ""));
                basic = Some((u.to_string(), p.to_string()));
            }
            "--stream" => stream = true,
            "--include" | "-i" => include = true,
            "--timeout" => {
                index += 1;
                let raw = args
                    .get(index)
                    .ok_or_else(|| "--timeout needs milliseconds".to_string())?;
                let ms = raw
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --timeout `{raw}`"))?;
                timeout_ms = Some(ms);
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option `{flag}`"));
            }
            value => positional.push(value.to_string()),
        }
        index += 1;
    }

    if positional.len() < 2 {
        return Err("send requires <method> and <url>".to_string());
    }
    if positional.len() > 2 {
        return Err(format!("unexpected argument `{}`", positional[2]));
    }

    Ok(SendArgs {
        method: positional[0].clone(),
        url: positional[1].clone(),
        headers,
        body,
        bearer,
        basic,
        stream,
        timeout_ms,
        include,
    })
}

fn parse_run_args(args: &[String]) -> Result<RunArgs, String> {
    let mut path: Option<PathBuf> = None;
    let mut env: Option<String> = None;
    let mut filter: Option<String> = None;
    let mut json = false;
    let mut bail = false;
    let mut timeout_ms: Option<u64> = None;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "--env" => {
                index += 1;
                let val = args
                    .get(index)
                    .ok_or_else(|| "--env needs an environment name".to_string())?;
                env = Some(val.clone());
            }
            "--filter" => {
                index += 1;
                let val = args
                    .get(index)
                    .ok_or_else(|| "--filter needs a search string".to_string())?;
                filter = Some(val.clone());
            }
            "--json" => json = true,
            "--bail" => bail = true,
            "--timeout" => {
                index += 1;
                let raw = args
                    .get(index)
                    .ok_or_else(|| "--timeout needs milliseconds".to_string())?;
                let ms = raw
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --timeout `{raw}`"))?;
                timeout_ms = Some(ms);
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            value => path = Some(PathBuf::from(value)),
        }
        index += 1;
    }

    let path = path.ok_or_else(|| "run requires <path>".to_string())?;
    Ok(RunArgs {
        path,
        env,
        filter,
        json,
        bail,
        timeout_ms,
    })
}

fn parse_export_args(args: &[String]) -> Result<ExportArgs, String> {
    let mut path: Option<PathBuf> = None;
    let mut format: Option<ExportFormat> = None;
    let mut out: Option<PathBuf> = None;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "--format" => {
                index += 1;
                let raw = args
                    .get(index)
                    .ok_or_else(|| "--format needs `har` or `json`".to_string())?;
                format = Some(match raw.to_ascii_lowercase().as_str() {
                    "har" => ExportFormat::Har,
                    "json" => ExportFormat::Json,
                    other => return Err(format!("unsupported format `{other}` (expected har|json)")),
                });
            }
            "--out" => {
                index += 1;
                let val = args
                    .get(index)
                    .ok_or_else(|| "--out needs a file path".to_string())?;
                out = Some(PathBuf::from(val));
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            value => path = Some(PathBuf::from(value)),
        }
        index += 1;
    }

    let path = path.ok_or_else(|| "export requires <path>".to_string())?;
    let format = format.ok_or_else(|| "export requires --format <har|json>".to_string())?;
    Ok(ExportArgs { path, format, out })
}

fn run_send(args: &[String]) -> ExitCode {
    let parsed = match parse_send_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => return fail(&msg),
    };

    let mut request = Request::new(
        format!("{} {}", parsed.method.to_ascii_uppercase(), parsed.url),
        Method::new(&parsed.method),
        &parsed.url,
    );
    request.headers = parsed
        .headers
        .into_iter()
        .map(|(k, v)| KeyValue::new(k, v))
        .collect();

    if let Some(raw_body) = parsed.body {
        let trimmed = raw_body.trim_start();
        let lang = if trimmed.starts_with('{') || trimmed.starts_with('[') {
            RawLanguage::Json
        } else {
            RawLanguage::Text
        };
        request.body = Body::raw(lang, raw_body);
    }

    if let Some(token) = parsed.bearer {
        request.auth = Auth::Bearer { token };
    } else if let Some((username, password)) = parsed.basic {
        request.auth = Auth::Basic { username, password };
    }

    let context = ExecutionContext {
        timeout_ms: parsed.timeout_ms,
        ..ExecutionContext::default()
    };

    let runtime = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(err) => return fail(&format!("cannot start async runtime: {err}")),
    };

    runtime.block_on(async move {
        let engine = match HttpEngine::new() {
            Ok(engine) => engine,
            Err(err) => return fail(&err.to_string()),
        };

        if parsed.stream {
            let (_tx, cancel) = tokio::sync::watch::channel(false);
            let include = parsed.include;
            let mut is_sse_stream = false;
            let result = engine
                .execute_streaming(&request, &context, cancel, |event| match event {
                    StreamEvent::Headers {
                        status,
                        status_text,
                        http_version,
                        headers,
                        is_sse,
                        ..
                    } => {
                        is_sse_stream = is_sse;
                        if include {
                            println!("{http_version} {status} {status_text}");
                            for h in headers {
                                println!("{}: {}", h.name, h.value);
                            }
                            println!();
                        }
                    }
                    StreamEvent::SseEvent(msg) => {
                        if let Some(ev) = msg.event {
                            println!("[{ev}] {}", msg.data);
                        } else {
                            println!("{}", msg.data);
                        }
                    }
                    StreamEvent::Chunk { bytes, .. } if !is_sse_stream => {
                        let _ = io::stdout().write_all(&bytes);
                        let _ = io::stdout().flush();
                    }
                    _ => {}
                })
                .await;

            match result {
                Ok(resp) => {
                    if !is_sse_stream && !resp.body.is_empty() && !resp.body.ends_with(b"\n") {
                        println!();
                    }
                    for warning in &resp.warnings {
                        eprintln!("warning: {warning}");
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => fail(&err.to_string()),
            }
        } else {
            match engine.execute(&request, &context).await {
                Ok(resp) => {
                    if parsed.include {
                        println!("{} {} {}", resp.http_version, resp.status, resp.status_text);
                        for h in &resp.headers {
                            println!("{}: {}", h.name, h.value);
                        }
                        println!();
                    }
                    let body = resp.pretty_body();
                    if !body.is_empty() {
                        println!("{body}");
                    }
                    for warning in &resp.warnings {
                        eprintln!("warning: {warning}");
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => fail(&err.to_string()),
            }
        }
    })
}

fn run_collection_cmd(args: &[String]) -> ExitCode {
    let parsed = match parse_run_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => return fail(&msg),
    };

    let collection = match load_collection(&parsed.path) {
        Ok(collection) => collection,
        Err(msg) => return fail(&msg),
    };

    let runtime = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(err) => return fail(&format!("cannot start async runtime: {err}")),
    };

    let options = RunOptions {
        filter: parsed.filter,
        bail_on_error: parsed.bail,
        timeout_ms: parsed.timeout_ms,
    };

    let report = runtime.block_on(async move {
        let engine = HttpEngine::new()?;
        Ok::<_, cottonapi_engine::ExecutionError>(
            engine
                .run_collection(&collection, parsed.env.as_deref(), &options)
                .await,
        )
    });

    let report = match report {
        Ok(report) => report,
        Err(err) => return fail(&err.to_string()),
    };

    if parsed.json {
        match serde_json::to_string_pretty(&report) {
            Ok(encoded) => println!("{encoded}"),
            Err(err) => return fail(&format!("cannot encode report: {err}")),
        }
    } else {
        println!(
            "collection: {} ({}ms)",
            report.collection_name, report.elapsed_ms
        );
        for item in &report.results {
            let badge = if item.passed { "PASS" } else { "FAIL" };
            let detail = if let Some(resp) = &item.response {
                format!("{} ({}ms)", resp.status, resp.elapsed_ms)
            } else if let Some(err) = &item.error {
                err.clone()
            } else {
                "error".to_string()
            };
            let prefix = if item.folder_path.is_empty() {
                String::new()
            } else {
                format!("{} / ", item.folder_path.join(" / "))
            };
            println!("[{badge}] {prefix}{} {} {} -> {detail}", item.name, item.method, item.url);
            if let Some(resp) = &item.response {
                for assertion in resp.assertions.iter().filter(|a| !a.passed) {
                    println!(
                        "  assertion failed: {} (expected `{}`, got `{}`)",
                        assertion.expression, assertion.expected, assertion.actual
                    );
                }
            }
        }
        println!(
            "summary: {} total, {} passed, {} failed",
            report.total, report.passed, report.failed
        );
    }

    if report.failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run_export(args: &[String]) -> ExitCode {
    let parsed = match parse_export_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => return fail(&msg),
    };

    let collection = match load_collection(&parsed.path) {
        Ok(collection) => collection,
        Err(msg) => return fail(&msg),
    };

    let encoded = match parsed.format {
        ExportFormat::Har => match export_har(&collection) {
            Ok(text) => text,
            Err(err) => return fail(&err.to_string()),
        },
        ExportFormat::Json => match serde_json::to_string_pretty(&collection) {
            Ok(text) => text,
            Err(err) => return fail(&format!("cannot encode collection: {err}")),
        },
    };

    if let Some(out_path) = &parsed.out {
        if let Err(err) = fs::write(out_path, &encoded) {
            return fail(&format!("cannot write {}: {err}", out_path.display()));
        }
    } else {
        println!("{encoded}");
    }

    ExitCode::SUCCESS
}

fn load_collection(path: &Path) -> Result<Collection, String> {
    match import_path(path) {
        Ok((collection, _)) => Ok(collection),
        Err(import_err) => {
            if path.is_dir() {
                return cottonapi_discovery::discover(path)
                    .map(|output| output.collection)
                    .map_err(|err| err.to_string());
            }
            if path.is_file() {
                if let Ok(source) = fs::read_to_string(path) {
                    if let Ok(collection) = serde_json::from_str::<Collection>(&source) {
                        return Ok(collection);
                    }
                }
            }
            Err(import_err.to_string())
        }
    }
}

fn run_import(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut want_json = false;
    let mut quiet = false;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "--out" => {
                index += 1;
                match args.get(index) {
                    Some(value) => out = Some(PathBuf::from(value)),
                    None => return fail("--out needs a file path"),
                }
            }
            "--json" => want_json = true,
            "--quiet" => quiet = true,
            value if value.starts_with("--") => return fail(&format!("unknown option `{value}`")),
            value => path = Some(PathBuf::from(value)),
        }
        index += 1;
    }

    let Some(path) = path else {
        return fail("import needs a path");
    };

    let (collection, report) = match import_path(&path) {
        Ok(result) => result,
        Err(error) => {
            if path.is_dir() {
                eprintln!(
                    "hint: this folder has no collection; try `cottonapi scan {}`",
                    path.display()
                );
            }
            return fail(&error.to_string());
        }
    };

    if want_json {
        match serde_json::to_string_pretty(&collection) {
            Ok(encoded) => println!("{encoded}"),
            Err(error) => return fail(&format!("cannot encode collection: {error}")),
        }
        return ExitCode::SUCCESS;
    }

    if let Some(out_path) = &out {
        let encoded = match serde_json::to_string_pretty(&collection) {
            Ok(encoded) => encoded,
            Err(error) => return fail(&format!("cannot encode collection: {error}")),
        };
        if let Err(error) = fs::write(out_path, encoded) {
            return fail(&format!("cannot write {}: {error}", out_path.display()));
        }
    }

    if !quiet {
        print_report(&report, out.as_deref());
    }

    ExitCode::SUCCESS
}

fn run_scan(args: &[String]) -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut want_json = false;
    let mut quiet = false;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "--out" => {
                index += 1;
                match args.get(index) {
                    Some(value) => out = Some(PathBuf::from(value)),
                    None => return fail("--out needs a file path"),
                }
            }
            "--json" => want_json = true,
            "--quiet" => quiet = true,
            value if value.starts_with("--") => return fail(&format!("unknown option `{value}`")),
            value => path = Some(PathBuf::from(value)),
        }
        index += 1;
    }

    let Some(path) = path else {
        return fail("scan needs a directory");
    };

    let (output, stats) = match discover_with_stats(&path, &DiscoveryOptions::default()) {
        Ok(result) => result,
        Err(error) => return fail(&error.to_string()),
    };

    if want_json {
        match serde_json::to_string_pretty(&output.collection) {
            Ok(encoded) => println!("{encoded}"),
            Err(error) => return fail(&format!("cannot encode collection: {error}")),
        }
        return ExitCode::SUCCESS;
    }

    if let Some(out_path) = &out {
        let encoded = match serde_json::to_string_pretty(&output.collection) {
            Ok(encoded) => encoded,
            Err(error) => return fail(&format!("cannot encode collection: {error}")),
        };
        if let Err(error) = fs::write(out_path, encoded) {
            return fail(&format!("cannot write {}: {error}", out_path.display()));
        }
    }

    if !quiet {
        println!("collection  : {}", output.collection.name);
        println!("source      : repo scan");
        println!("path        : {}", path.display());
        println!("repos       : {}", stats.repos);
        println!("files       : {}", stats.files_scanned);
        println!("requests    : {}", output.collection.request_count());
        println!("duplicates  : {}", stats.duplicates);
        if stats.limit_hit {
            println!("limit       : file limit reached, results are partial");
        }
        if let Some(written) = &out {
            println!("written     : {}", written.display());
        }
        for (source, count) in &stats.extractor_counts {
            println!("  {source:<10} {count}");
        }
        if !output.warnings.is_empty() {
            println!("warnings    : {}", output.warnings.len());
            for warning in output.warnings.iter().take(10) {
                println!("  - {warning}");
            }
        }
    }

    ExitCode::SUCCESS
}

fn run_detect(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        return fail("detect needs a path");
    };
    let kind = detect(&PathBuf::from(path));
    println!("{}", kind.label());
    if kind.is_supported() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn print_report(report: &ImportReport, written: Option<&Path>) {
    println!("collection : {}", report.name);
    println!("source     : {}", report.source.label());
    println!("path       : {}", report.path.display());
    println!("requests   : {}", report.requests);
    println!("folders    : {}", report.folders);
    println!("environments: {}", report.environments);

    if let Some(written) = written {
        println!("written    : {}", written.display());
    }

    if report.warnings.is_empty() {
        return;
    }

    println!("warnings   : {}", report.warnings.len());
    for warning in report.warnings.iter().take(20) {
        println!("  - {warning}");
    }
    if report.warnings.len() > 20 {
        println!("  ... and {} more", report.warnings.len() - 20);
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("error: {message}");
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::{
        parse_export_args, parse_run_args, parse_send_args, ExportArgs, ExportFormat, RunArgs,
        SendArgs,
    };
    use std::path::PathBuf;

    fn vec_s(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_send_arguments() {
        let parsed = parse_send_args(&vec_s(&[
            "POST",
            "https://api.dev/users",
            "-H",
            "Accept: application/json",
            "-H",
            "X-Trace: 1",
            "-d",
            "{\"name\":\"ada\"}",
            "--bearer",
            "tok",
            "--stream",
            "--timeout",
            "2500",
            "--include",
        ]))
        .expect("parse send");

        assert_eq!(
            parsed,
            SendArgs {
                method: "POST".into(),
                url: "https://api.dev/users".into(),
                headers: vec![
                    ("Accept".into(), "application/json".into()),
                    ("X-Trace".into(), "1".into()),
                ],
                body: Some("{\"name\":\"ada\"}".into()),
                bearer: Some("tok".into()),
                basic: None,
                stream: true,
                timeout_ms: Some(2500),
                include: true,
            }
        );

        let basic = parse_send_args(&vec_s(&[
            "GET",
            "https://api.dev",
            "--basic",
            "user:p:w",
        ]))
        .expect("parse basic");
        assert_eq!(basic.basic, Some(("user".into(), "p:w".into())));
    }

    #[test]
    fn rejects_invalid_send_arguments() {
        assert!(parse_send_args(&vec_s(&["GET"])).is_err());
        assert!(parse_send_args(&vec_s(&["GET", "https://x.dev", "-H", "bad"])).is_err());
        assert!(parse_send_args(&vec_s(&["GET", "https://x.dev", "--timeout", "abc"])).is_err());
    }

    #[test]
    fn parses_run_arguments() {
        let parsed = parse_run_args(&vec_s(&[
            "collection.json",
            "--env",
            "prod",
            "--filter",
            "users",
            "--json",
            "--bail",
            "--timeout",
            "1000",
        ]))
        .expect("parse run");

        assert_eq!(
            parsed,
            RunArgs {
                path: PathBuf::from("collection.json"),
                env: Some("prod".into()),
                filter: Some("users".into()),
                json: true,
                bail: true,
                timeout_ms: Some(1000),
            }
        );
        assert!(parse_run_args(&vec_s(&["--json"])).is_err());
    }

    #[test]
    fn parses_export_arguments() {
        let parsed = parse_export_args(&vec_s(&[
            "col.json",
            "--format",
            "har",
            "--out",
            "out.har",
        ]))
        .expect("parse export");
        assert_eq!(
            parsed,
            ExportArgs {
                path: PathBuf::from("col.json"),
                format: ExportFormat::Har,
                out: Some(PathBuf::from("out.har")),
            }
        );

        let json_fmt =
            parse_export_args(&vec_s(&["col.json", "--format", "json"])).expect("json fmt");
        assert_eq!(json_fmt.format, ExportFormat::Json);
        assert!(parse_export_args(&vec_s(&["col.json", "--format", "yaml"])).is_err());
        assert!(parse_export_args(&vec_s(&["col.json"])).is_err());
    }
}
