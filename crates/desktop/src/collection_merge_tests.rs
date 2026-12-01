use super::merge_collection;
use cottonapi_core::{
    Body, Collection, Folder, Item, KeyValue, Method, RawLanguage, Request,
};

fn request(method: &str, name: &str, url: &str) -> Request {
    Request::new(name, Method::new(method), url)
}

fn collection_with_requests(name: &str, requests: Vec<Request>) -> Collection {
    let mut collection = Collection::new(name);
    let mut folder = Folder::new("users");
    folder.items = requests
        .into_iter()
        .map(|request| Item::Request(Box::new(request)))
        .collect();
    collection.root.items.push(Item::Folder(Box::new(folder)));
    collection
}

#[test]
fn keeps_existing_values_and_adds_inferred_fields() {
    let mut existing_request = request("GET", "GET /api/v1/users/:id", "{{base}}/api/v1/users/:id");
    existing_request
        .headers
        .push(KeyValue::new("X-Trace", "existing"));
    let existing = collection_with_requests("users", vec![existing_request]);

    let mut refreshed_request = request("GET", "Get user", "/api/v1/users/:id");
    refreshed_request
        .headers
        .push(KeyValue::new("X-Trace", "inferred"));
    refreshed_request
        .headers
        .push(KeyValue::new("X-Request-ID", ""));
    refreshed_request.query.push(KeyValue::new("page", "1"));
    refreshed_request.body = Body::raw(RawLanguage::Json, "{\"id\":1}");
    let refreshed = collection_with_requests("users", vec![refreshed_request]);

    let (merged, report) = merge_collection(&existing, refreshed);

    assert_eq!(report.matched, 1);
    assert_eq!(report.added, 0);
    assert_eq!(report.preserved, 0);

    let Item::Folder(folder) = &merged.root.items[0] else {
        panic!("expected folder");
    };
    let Item::Request(merged_request) = &folder.items[0] else {
        panic!("expected request");
    };
    assert_eq!(merged_request.url, "{{base}}/api/v1/users/:id");
    assert_eq!(merged_request.name, "Get user");
    assert_eq!(
        merged_request
            .headers
            .iter()
            .find(|header| header.name == "X-Trace")
            .map(|header| header.value.as_str()),
        Some("existing")
    );
    assert!(merged_request
        .headers
        .iter()
        .any(|header| header.name == "X-Request-ID"));
    assert_eq!(merged_request.query[0].name, "page");
    assert_eq!(merged_request.body, Body::raw(RawLanguage::Json, "{\"id\":1}"));
}

#[test]
fn keeps_custom_names_and_bodies() {
    let mut existing_request = request("POST", "Create merchant", "{{base}}/api/v1/merchants");
    existing_request.body = Body::raw(RawLanguage::Json, "{\"custom\":true}");
    let existing = collection_with_requests("merchants", vec![existing_request]);

    let mut refreshed_request = request("POST", "POST /api/v1/merchants", "/api/v1/merchants");
    refreshed_request.body = Body::raw(RawLanguage::Json, "{}");
    let refreshed = collection_with_requests("merchants", vec![refreshed_request]);

    let (merged, _) = merge_collection(&existing, refreshed);
    let Item::Folder(folder) = &merged.root.items[0] else {
        panic!("expected folder");
    };
    let Item::Request(merged_request) = &folder.items[0] else {
        panic!("expected request");
    };
    assert_eq!(merged_request.name, "Create merchant");
    assert_eq!(
        merged_request.body,
        Body::raw(RawLanguage::Json, "{\"custom\":true}")
    );
}

#[test]
fn preserves_requests_missing_from_the_source() {
    let existing = collection_with_requests(
        "users",
        vec![request("GET", "Manual request", "/manual/endpoint")],
    );
    let refreshed = collection_with_requests(
        "users",
        vec![request("GET", "Get users", "/api/v1/users")],
    );

    let (merged, report) = merge_collection(&existing, refreshed);

    assert_eq!(report.added, 1);
    assert_eq!(report.preserved, 1);
    assert_eq!(merged.request_count(), 2);
    assert!(merged.root.items.iter().any(|item| match item {
        Item::Request(request) => request.name == "Manual request",
        Item::Folder(_) => false,
    }));
}

#[test]
fn drops_old_duplicates_that_no_longer_exist() {
    let mut first = request("GET", "GET /api/v1/users", "/api/v1/users");
    first.source = Some(String::from("routes.go"));
    let mut duplicate = request("GET", "GET /api/v1/users", "http://localhost/api/v1/users");
    duplicate.source = Some(String::from("docs/swagger.json"));
    let existing = collection_with_requests("users", vec![first, duplicate]);

    let mut refreshed_request = request("GET", "Get users", "/api/v1/users");
    refreshed_request.source = Some(String::from("routes.go"));
    let refreshed = collection_with_requests("users", vec![refreshed_request]);

    let (merged, report) = merge_collection(&existing, refreshed);

    assert_eq!(report.matched, 1);
    assert_eq!(report.added, 0);
    assert_eq!(report.preserved, 0);
    assert_eq!(merged.request_count(), 1);
}

#[test]
fn matches_changed_prefixes_from_the_same_source_file() {
    let mut existing_request = request("GET", "GET /Branch/get-channel", "{{base}}/Branch/get-channel");
    existing_request.source = Some(String::from("src/branch/routes.go"));
    existing_request
        .headers
        .push(KeyValue::new("X-Trace", "keep-me"));
    let existing = collection_with_requests("branch", vec![existing_request]);

    let mut refreshed_request = request("GET", "Get channel list", "/api/v1/get-channel");
    refreshed_request.source = Some(String::from("src/branch/routes.go"));
    let refreshed = collection_with_requests("branch", vec![refreshed_request]);

    let (merged, report) = merge_collection(&existing, refreshed);

    assert_eq!(report.matched, 1);
    assert_eq!(report.preserved, 0);
    let Item::Folder(folder) = &merged.root.items[0] else {
        panic!("expected folder");
    };
    let Item::Request(merged_request) = &folder.items[0] else {
        panic!("expected request");
    };
    assert_eq!(merged_request.url, "{{base}}/api/v1/get-channel");
    assert_eq!(merged_request.name, "Get channel list");
    assert_eq!(merged_request.headers[0].value, "keep-me");
}

#[test]
fn matches_requests_with_different_parameter_names() {
    let existing = collection_with_requests(
        "users",
        vec![request("GET", "GET /users/:userId", "{{base}}/users/:userId")],
    );
    let refreshed = collection_with_requests(
        "users",
        vec![request("GET", "Get user", "/users/{user_id}")],
    );

    let (merged, report) = merge_collection(&existing, refreshed);

    assert_eq!(report.matched, 1);
    assert_eq!(report.added, 0);
    assert_eq!(report.preserved, 0);
    assert_eq!(merged.request_count(), 1);
    let Item::Folder(folder) = &merged.root.items[0] else {
        panic!("expected folder");
    };
    let Item::Request(merged_request) = &folder.items[0] else {
        panic!("expected request");
    };
    assert_eq!(merged_request.url, "{{base}}/users/:userId");
    assert_eq!(merged_request.name, "Get user");
}
