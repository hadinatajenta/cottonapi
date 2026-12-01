use super::extract;
use crate::scan::FileKind;
use crate::scan::SourceFile;
use std::fs;
use std::path::{Path, PathBuf};

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cottonapi-discovery-express-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("routes/third_party")).expect("mkdir");
    dir
}

fn source_file(path: &Path, relative: &str) -> SourceFile {
    SourceFile {
        path: path.to_path_buf(),
        relative: relative.to_string(),
        kind: FileKind::Express,
    }
}

#[test]
fn composes_mount_prefixes_and_export_members() {
    let dir = workspace("mounts");
    let app = dir.join("app.js");
    let users = dir.join("routes/users.js");
    let index = dir.join("routes/third_party/index.js");
    let micro = dir.join("routes/third_party/microCmEdc.js");
    let unmounted = dir.join("routes/unmounted.js");

    fs::write(
        &app,
        r#"const express = require('express');
const app = express();
const usersRouter = require('./routes/users');
const thirdPartyRouter = require('./routes/third_party');
app.use('/api/v1/users', verifyToken, usersRouter);
app.use('/api/v1/third-party/micro-cm-edc', thirdPartyApiKey, thirdPartyRouter.microCmEdc);
app.use(express.static('public'));
"#,
    )
    .expect("write");
    fs::write(
        &users,
        r#"const express = require('express');
const router = express.Router();
router.get('/list', handler);
router.post('/create', handler);
axios.get('/ignored');
module.exports = router;
"#,
    )
    .expect("write");
    fs::write(
        &index,
        r#"const microCmEdc = require('./microCmEdc');
module.exports = { microCmEdc };
"#,
    )
    .expect("write");
    fs::write(
        &micro,
        r#"const express = require('express');
const router = express.Router();
router.post('/submit', handler);
module.exports = router;
"#,
    )
    .expect("write");
    fs::write(
        &unmounted,
        r#"const express = require('express');
const router = express.Router();
router.get('/standalone', handler);
module.exports = router;
"#,
    )
    .expect("write");

    let files = vec![
        source_file(&app, "app.js"),
        source_file(&users, "routes/users.js"),
        source_file(&micro, "routes/third_party/microCmEdc.js"),
        source_file(&unmounted, "routes/unmounted.js"),
    ];

    let (requests, warnings) = extract(&files, Some("http://localhost:5000"));
    assert!(warnings.is_empty());
    assert_eq!(requests.len(), 4);
    assert!(requests
        .iter()
        .any(|request| request.url == "http://localhost:5000/api/v1/users/list"));
    assert!(requests
        .iter()
        .any(|request| request.url == "http://localhost:5000/api/v1/users/create"));
    assert!(requests.iter().any(
        |request| request.url == "http://localhost:5000/api/v1/third-party/micro-cm-edc/submit"
    ));
    assert!(requests
        .iter()
        .any(|request| request.url == "http://localhost:5000/standalone"));
    assert!(!requests
        .iter()
        .any(|request| request.url.contains("ignored")));
    assert!(!requests
        .iter()
        .any(|request| request.url.contains("static")));
}

#[test]
fn emits_requests_for_every_mount_of_the_same_router() {
    let dir = workspace("twice");
    let app = dir.join("app.js");
    let merchants = dir.join("routes/merchants.js");
    fs::write(
        &app,
        "const express = require('express');\nconst app = express();\nconst merchants = require('./routes/merchants');\napp.use('/api/v1/merchants', merchants);\napp.use('/api/v2/merchants', merchants);\n",
    )
    .expect("write");
    fs::write(
        &merchants,
        "const express = require('express');\nconst router = express.Router();\nrouter.get('/inbox', handler);\nmodule.exports = router;\n",
    )
    .expect("write");

    let files = vec![
        source_file(&app, "app.js"),
        source_file(&merchants, "routes/merchants.js"),
    ];
    let (requests, _) = extract(&files, None);
    assert_eq!(requests.len(), 2);
    assert!(requests
        .iter()
        .any(|request| request.url == "/api/v1/merchants/inbox"));
    assert!(requests
        .iter()
        .any(|request| request.url == "/api/v2/merchants/inbox"));
}

#[test]
fn ignores_files_without_express_usage() {
    let dir = workspace("noise");
    let file = dir.join("noise.js");
    fs::write(&file, "function x(req) { return req.get('/nope'); }\n").expect("write");
    let (requests, _) = extract(&[source_file(&file, "noise.js")], None);
    assert!(requests.is_empty());
}
