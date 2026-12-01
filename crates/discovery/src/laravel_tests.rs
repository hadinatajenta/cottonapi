use super::extract;
use std::fs;
use std::path::PathBuf;

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cottonapi-discovery-laravel-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

#[test]
fn composes_laravel_prefixes_and_resources() {
    let dir = workspace("laravel");
    let path = dir.join("api.php");
    fs::write(
        &path,
        r#"<?php
Route::prefix('v1')->group(function () {
    Route::middleware('auth')->group(function () {
        Route::get('users/{id}', [UserController::class, 'show']);
    });
    Route::apiResource('items', ItemController::class);
    Route::match(['get', 'post'], 'ping', [PingController::class, 'handle']);
});
// Route::get('commented', [FakeController::class, 'index']);
"#,
    )
    .expect("write");

    let (requests, warnings) = extract(&path, "routes/api.php", Some("http://localhost:8000"));
    assert!(warnings.is_empty());
    assert_eq!(requests.len(), 8);

    let show = requests
        .iter()
        .find(|request| request.url.ends_with("/v1/users/{id}"))
        .expect("show");
    assert_eq!(show.method.as_str(), "GET");
    assert_eq!(show.path_params[0].name, "id");

    let resource_paths: Vec<&str> = requests
        .iter()
        .filter(|request| request.url.contains("/v1/items"))
        .map(|request| request.method.as_str())
        .collect();
    assert!(resource_paths.contains(&"GET"));
    assert!(resource_paths.contains(&"POST"));
    assert!(resource_paths.contains(&"PUT"));
    assert!(resource_paths.contains(&"DELETE"));

    assert!(requests
        .iter()
        .any(|request| request.method.as_str() == "POST" && request.url.ends_with("/v1/ping")));
    assert!(!requests
        .iter()
        .any(|request| request.url.contains("commented")));
}

#[test]
fn composes_lumen_group_prefixes() {
    let dir = workspace("lumen");
    let path = dir.join("api.php");
    fs::write(
        &path,
        r#"<?php
$router->get('/', function () use ($router) { return 'ok'; });
$router->group(['prefix' => 'mms/v1', 'namespace' => 'V1'], function () use ($router) {
    $router->post('/inquiryOwner', 'OwnerController@inquiryOwner');
    $app->get('status', 'StatusController@index');
});
"#,
    )
    .expect("write");

    let (requests, warnings) = extract(&path, "routes/api.php", Some("http://localhost:8080"));
    assert!(warnings.is_empty());
    assert_eq!(requests.len(), 3);
    assert!(requests
        .iter()
        .any(|request| request.url == "http://localhost:8080/mms/v1/inquiryOwner"));
    assert!(requests
        .iter()
        .any(|request| request.url == "http://localhost:8080/mms/v1/status"));
    assert!(requests
        .iter()
        .any(|request| request.url == "http://localhost:8080/"));
}

#[test]
fn supports_any_and_multi_line_groups() {
    let dir = workspace("any");
    let path = dir.join("web.php");
    fs::write(
        &path,
        r#"<?php
Route::any('webhook', [HookController::class, 'handle']);
Route::group(
    ['prefix' => 'reports'],
    function () {
        Route::get('daily', [ReportController::class, 'daily']);
    }
);
"#,
    )
    .expect("write");

    let (requests, _) = extract(&path, "routes/web.php", None);
    assert_eq!(requests.len(), 2);
    assert!(requests
        .iter()
        .any(|request| request.method.as_str() == "ANY" && request.url == "/webhook"));
    assert!(requests
        .iter()
        .any(|request| request.url == "/reports/daily"));
}
