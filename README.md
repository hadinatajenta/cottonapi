# CottonAPI

Featherweight native API client in Rust. Import-first, zero telemetry, fully offline: reads Bruno `.bru` collections, Postman v2.x collections & environments, HAR 1.2 archives, cURL commands, and auto-discovers API routes from source repositories.

Status: **phase 2 — HTTP/1.1 + HTTP/2 engine, streaming, assertions, HAR & cURL, CLI runner & Bruno/Postman-style native desktop UI**.

## Features

- **Import & Export**:
  - Bruno `.bru` collections/requests, Postman v2.x collections & environments, HAR 1.2 import/export, and canonical JSON export.
  - **Paste cURL** parser (`parse_curl`) and multi-line **Copy cURL** generator (`to_curl`).
  - **Drag & Drop** files/folders directly onto the desktop window to import.
- **Repo Scan (no collection needed)**: Discovers routes from OpenAPI/Swagger (v2 & v3, JSON/YAML), `.http`/`.rest` files, Laravel/Lumen, Go (`gin`, `fiber`, `gorilla/mux`, `net/http`, swaggo), and Express, with base URLs inferred from `.env`.
- **Execution Engine (`cottonapi-engine`)**:
  - HTTP/1.1 + HTTP/2 via `reqwest` (`rustls-tls`)
  - First-class streaming responses (`text/event-stream` SSE incremental parser, NDJSON, chunked body) with cancellation and body size cap
  - Variable interpolation (`{{var}}`, `$timestamp`, `$isoTimestamp`, `$randomInt`, `$guid`) and `:param` / `{param}` path parameter substitution
  - Collection → Environment → Folder → Request inheritance for variables, headers, and auth (`Bearer`, `Basic`, `ApiKey`)
  - Declarative response assertions (`res.status`, `res.responseTime`, `res.headers.*`, `res.body`, JSON dotted/array paths, `eq`/`neq`/`gt`/`gte`/`lt`/`lte`/`contains`/`isJson`/`length`/etc.)
- **Native Desktop App (`cottonapi-desktop`, `eframe`/`egui` + CottonData design system)**:
  - **Activity Rail & Multi-Collection Sidebar**: Collections tree (CRUD, Duplicate, Rename, Copy cURL, Run, Export HAR/JSON, Rescan), Environments manager + interactive Environment Editor tab, and searchable Request History.
  - **Import Collection Modal**: One-click cards for Bruno Collection, `.bru`, Postman Collection, Postman Environment, HAR 1.2, Paste cURL, and Repo Scan.
  - **Multi-Tab Workspace & Flexible Split**: Tab bar with method badges and dirty indicator; toggleable side-by-side (Bruno style) or top/bottom (Postman style) resizable split; Light/Dark CottonData theme.
  - **Interactive Request Builder**: Editable title, unified `[ Method | URL | Send ]` bar with `{{var}}` highlighting, interactive Key-Value tables (`Params`, `Path Variables`, `Headers`), syntax-highlighted `JSON`/`XML` body editor (`Beautify`), `GraphQL`, `Form URL-Encoded`, `Multipart` with native file picker, structured `Auth` forms, `Assertions` builder with presets, and `Docs`.
  - **Rich Response Viewer**: Syntax-highlighted `Body` (`Pretty`/`Raw`/`Wrap`/Search/Copy/Save), `Headers` table, green/red `Assertions` cards, live `Stream` SSE cards, status pill, and duration/size/HTTP version metrics.
  - **Cross-App Contract Graph**: a per-collection **Contracts** tab connects endpoints to CottonData schema JSON, shows mapped tables, field/type findings and unmapped endpoints, and writes a Markdown report into a CottonMD vault. A setup panel detects whether CottonData, the `cotton` CLI and CottonMD are installed and guides users who only have some of them.
  - **Collection Runner Modal** and persistent workspace state (`~/Library/Application Support/CottonAPI/workspace.json`).

## Quick start

```bash
# Run workspace tests & clippy
cargo test --workspace
cargo clippy --all-targets -- -D warnings

# Build & install /Applications/CottonAPI.app
./scripts/bundle-macos.sh --install
```

### CLI

```bash
cottonapi detect ~/api
cottonapi import ~/api --out api.json
cottonapi scan ~/project --out routes.json
cottonapi export ~/api --format har --out api.har

cottonapi send GET https://httpbin.org/get --include
cottonapi send POST https://httpbin.org/post -H "Content-Type: application/json" -d '{"ok":true}'
cottonapi run ~/api --env local --bail
```

Exit codes: `0` success (or all collection assertions passed), `1` unsupported input, request failure, or failed assertions.

## Supported formats

| Input | Detection | Support |
|---|---|---|
| Bruno collection directory | `bruno.json` or `.bru` files | Import, edit, run, export (JSON/HAR/cURL) |
| Bruno single request | `.bru` file | Import, edit, run, export |
| Postman collection v2.x | JSON with `info` + `item` | Import, edit, run, export (JSON/HAR/cURL) |
| Postman environment | JSON with `values` | Import & edit in Environment Manager |
| HAR archive (1.2) | JSON with `log.entries` | Import & export |
| cURL command | `curl ...` | Import (`parse_curl`) & export (`to_curl`) |
| Source repository | `go.mod`, `composer.json`, `package.json`, etc. | `scan` route discovery & `run` |

## Layout

| Crate | Responsibility |
|---|---|
| `cottonapi-core` | Canonical model: request, folder, collection, body, auth, variables, assertions, scripts |
| `cottonapi-bru` | `.bru` lexer, pair parser, request builder, collection walker |
| `cottonapi-postman` | Postman v2.x collection & environment schema and mapping |
| `cottonapi-import` | Format detection, Bruno/Postman/HAR/cURL import, HAR 1.2 & cURL export |
| `cottonapi-discovery` | Scans repositories for routes (OpenAPI, `.http`, Laravel, Go, Express) |
| `cottonapi-engine` | `reqwest` HTTP/1.1+HTTP/2 engine, SSE streaming, interpolation, inheritance, assertions, runner |
| `cottonapi-desktop` | Native desktop client (`eframe`/`egui` + `rfd` + `egui-phosphor`, `CottonAPI.app`) |
| `cottonapi-cli` | `cottonapi` CLI (`import`, `scan`, `detect`, `send`, `run`, `export`) |

## Desktop app & macOS bundle

```bash
cargo run -p cottonapi-desktop -- --open ~/api
cargo run -p cottonapi-desktop -- --smoke --open ~/api

# Generate CottonData-style app icons (assets/AppIcon*.png + assets/AppIcon.icns)
python3 scripts/export-icons.py

# Package dist/CottonAPI.app and install to /Applications/CottonAPI.app
./scripts/bundle-macos.sh --install
```

## Testing

```bash
cargo test --workspace                  # 162 tests across 8 crates
cargo clippy --all-targets -- -D warnings
```

## Roadmap

1. **Import & Discovery (done)** — Bruno, Postman collections & environments, HAR 1.2 import/export, cURL import/export, repo scanner.
2. **Engine & Desktop (done)** — HTTP/1.1 + HTTP/2 via `reqwest`, SSE streaming viewer, interpolation, inheritance, assertions, CLI runner, Bruno/Postman-style `eframe` desktop client.
3. **Scripting & Protocols (next)** — JS pre/post scripts via `rquickjs`, macOS Keychain secrets, WebSocket (`tokio-tungstenite`), gRPC (`tonic`), mock server (`axum`).

## License

MIT OR Apache-2.0.
