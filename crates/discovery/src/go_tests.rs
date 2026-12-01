use super::extract;
use std::fs;
use std::path::PathBuf;

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cottonapi-discovery-go-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

#[test]
fn composes_gin_and_fiber_groups() {
    let dir = workspace("gin");
    let path = dir.join("routes.go");
    fs::write(
        &path,
        r#"package router

func Register(r *gin.Engine, app *fiber.App) {
    route := r.Group("/api/v1")
    imageQris := route.Group("/image-qris")
    imageQris.GET("/:id", handler)
    route.GET("relative", handler)
    r.GET("/health", handler)
    app.Get("/api/users", handler)
    // r.GET("/commented", handler)
}
"#,
    )
    .expect("write");

    let (requests, warnings) = extract(&path, "routes.go", Some("http://localhost:9000"));
    assert!(warnings.is_empty());
    assert_eq!(requests.len(), 4);
    assert!(requests
        .iter()
        .any(|request| request.url == "http://localhost:9000/api/v1/image-qris/:id"));
    assert!(requests
        .iter()
        .any(|request| request.url == "http://localhost:9000/api/v1/relative"));
    assert!(requests
        .iter()
        .any(|request| request.url == "http://localhost:9000/health"));
    assert!(requests
        .iter()
        .any(|request| request.url == "http://localhost:9000/api/users"));
    assert!(!requests
        .iter()
        .any(|request| request.url.contains("commented")));
}

#[test]
fn reads_gorilla_and_net_http_handlers() {
    let dir = workspace("gorilla");
    let path = dir.join("main.go");
    fs::write(
        &path,
        r#"package main

func main() {
    r := mux.NewRouter()
    r.HandleFunc("/demo", handler).Methods("POST")
    r.HandleFunc("/healthz", handler).Methods("GET")
    http.HandleFunc("/legacy", handler)
}
"#,
    )
    .expect("write");

    let (requests, _) = extract(&path, "main.go", None);
    assert!(requests
        .iter()
        .any(|request| request.method.as_str() == "POST" && request.url == "/demo"));
    assert!(requests
        .iter()
        .any(|request| request.method.as_str() == "GET" && request.url == "/healthz"));
    assert!(requests
        .iter()
        .any(|request| request.method.as_str() == "GET" && request.url == "/legacy"));
}

#[test]
fn reads_swaggo_annotations_with_summaries() {
    let dir = workspace("swaggo");
    let path = dir.join("controller.go");
    fs::write(
        &path,
        r#"package controller

// GetInbox
// @Summary Get inbox
// @Router /api/mcs/inbox [get]
func GetInbox() {}

// @Router /api/mcs/send [post]
func Send() {}
"#,
    )
    .expect("write");

    let (requests, _) = extract(&path, "controller.go", Some("http://localhost:3000"));
    assert_eq!(requests.len(), 2);
    let inbox = requests
        .iter()
        .find(|request| request.url.ends_with("/api/mcs/inbox"))
        .expect("inbox");
    assert_eq!(inbox.name, "Get inbox");
    let send = requests
        .iter()
        .find(|request| request.url.ends_with("/api/mcs/send"))
        .expect("send");
    assert_eq!(send.name, "POST /api/mcs/send");
}

#[test]
fn ignores_unrelated_get_calls() {
    let dir = workspace("noise");
    let path = dir.join("noise.go");
    fs::write(
        &path,
        r#"package noise

func handler(req *http.Request) {
    value := req.Header.Get("Content-Type")
    other := ctx.Get("Authorization", "NOT_FOUND")
    _ = value
    _ = other
}
"#,
    )
    .expect("write");

    let (requests, _) = extract(&path, "noise.go", None);
    assert!(requests.is_empty());
}
