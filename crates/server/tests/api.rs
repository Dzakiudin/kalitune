use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use kalitune_core::{AudioKind, Song, SongSummary};
use kalitune_server::library::{LibError, Library};
use serde_json::{Value, json};
use tower::ServiceExt;

fn setup() -> (tempfile::TempDir, Router) {
    let dir = tempfile::tempdir().unwrap();
    let lib = Arc::new(Library::open(dir.path().join("library")).unwrap());
    (dir, kalitune_server::app(lib))
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, Vec<u8>) {
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, bytes)
}

fn get(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

fn json_req(method: &str, uri: &str, v: &Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(v.to_string()))
        .unwrap()
}

async fn list(app: &Router) -> Vec<SongSummary> {
    let (st, body) = send(app, get("/api/songs")).await;
    assert_eq!(st, StatusCode::OK);
    serde_json::from_slice(&body).unwrap()
}

#[tokio::test]
async fn seeds_presets() {
    let (_d, app) = setup();
    assert_eq!(list(&app).await.len(), 5);
}

#[tokio::test]
async fn create_get_put_delete() {
    let (_d, app) = setup();
    let new = json!({"title":"Lagu Saya","tab":"1 2 3","bpm":90,"keys":17});
    let (st, body) = send(&app, json_req("POST", "/api/songs", &new)).await;
    assert_eq!(st, StatusCode::CREATED);
    let song: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(song.id, "lagu-saya");

    let (st, body) = send(&app, json_req("POST", "/api/songs", &new)).await;
    assert_eq!(st, StatusCode::CREATED);
    let second: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(second.id, "lagu-saya-2");

    let (st, body) = send(&app, get("/api/songs/lagu-saya")).await;
    assert_eq!(st, StatusCode::OK);
    let mut got: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(got.notes.len(), 3);

    got.title = "Judul Baru".into();
    let (st, _) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/lagu-saya",
            &serde_json::to_value(&got).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (_, body) = send(&app, get("/api/songs/lagu-saya")).await;
    let got: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(got.title, "Judul Baru");

    // id di body harus sama dengan id di URL
    let mut other = got.clone();
    other.id = "lain".into();
    let (st, _) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/lagu-saya",
            &serde_json::to_value(&other).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _) = send(
        &app,
        Request::delete("/api/songs/lagu-saya")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, _) = send(&app, get("/api/songs/lagu-saya")).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn bad_id_rejected() {
    let (_d, app) = setup();
    for uri in [
        "/api/songs/..%2Fetc",
        "/api/songs/A_B",
        "/api/songs/..%5Cetc",
    ] {
        let (st, _) = send(&app, get(uri)).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{uri}");
    }
    let (st, _) = send(
        &app,
        Request::delete("/api/songs/..%2Fetc")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn corrupt_song_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let lib = Library::open(root.clone()).unwrap();
    std::fs::create_dir_all(root.join("rusak")).unwrap();
    std::fs::write(root.join("rusak/song.json"), "{").unwrap();
    std::fs::create_dir_all(root.join("kosong")).unwrap();
    let app = kalitune_server::app(Arc::new(lib));
    assert_eq!(list(&app).await.len(), 5);
}

#[tokio::test]
async fn empty_tab_rejected() {
    let (_d, app) = setup();
    let new = json!({"title":"X","tab":"abc","bpm":90,"keys":17});
    let (st, body) = send(&app, json_req("POST", "/api/songs", &new)).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert!(v["error"].is_string());
}

fn upload(uri: &str, ct: &str, n: usize) -> Request<Body> {
    Request::post(uri)
        .header(header::CONTENT_TYPE, ct)
        .body(Body::from(vec![7u8; n]))
        .unwrap()
}

#[tokio::test]
async fn audio_upload_and_range() {
    let (_d, app) = setup();
    let (st, body) = send(
        &app,
        upload("/api/songs/twinkle/audio/backing", "audio/mpeg", 1000),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let song: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(song.audio.len(), 1);
    assert_eq!(song.audio[0].kind, AudioKind::Backing);
    assert_eq!(song.audio[0].file, "backing.mp3");

    let req = Request::get("/api/songs/twinkle/audio/backing")
        .header(header::RANGE, "bytes=0-9")
        .body(Body::empty())
        .unwrap();
    let (st, body) = send(&app, req).await;
    assert_eq!(st, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body.len(), 10);

    let (st, _) = send(&app, get("/api/songs/twinkle/audio/original")).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // mengganti trek jenis sama menghapus file lama
    let (st, body) = send(
        &app,
        upload("/api/songs/twinkle/audio/backing", "audio/wav", 50),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let song: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(song.audio.len(), 1);
    assert_eq!(song.audio[0].file, "backing.wav");
}

#[tokio::test]
async fn audio_replace_removes_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let lib = Library::open(root.clone()).unwrap();
    lib.save_audio("twinkle", AudioKind::Backing, "mp3", b"abc")
        .unwrap();
    lib.save_audio("twinkle", AudioKind::Backing, "wav", b"def")
        .unwrap();
    assert!(!root.join("twinkle/backing.mp3").exists());
    assert!(root.join("twinkle/backing.wav").exists());
    assert!(lib.get("twinkle").unwrap().audio.len() == 1);
}

#[tokio::test]
async fn audio_wrong_type() {
    let (_d, app) = setup();
    let (st, _) = send(
        &app,
        upload("/api/songs/twinkle/audio/backing", "text/plain", 10),
    )
    .await;
    assert_eq!(st, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let (st, _) = send(
        &app,
        upload("/api/songs/twinkle/audio/bogus", "audio/mpeg", 10),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn put_rejects_bad_notes() {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::open(dir.path().join("library")).unwrap();
    let base = lib.get("twinkle").unwrap();
    let mutations: [fn(&mut Song); 5] = [
        |s| s.notes[0].beat = f64::NAN,
        |s| s.notes[0].dur = 0.0,
        |s| s.notes[0].dur = f64::INFINITY,
        |s| s.notes[0].beat = -1.0,
        |s| s.offset_sec = f64::INFINITY,
    ];
    for m in mutations {
        let mut s = base.clone();
        m(&mut s);
        assert!(matches!(lib.put(&s), Err(LibError::Invalid(_))));
    }
    assert!(lib.put(&base).is_ok());
}

#[tokio::test]
async fn seeding_only_when_no_subfolders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    std::fs::create_dir_all(root.join("asing")).unwrap();
    let lib = Library::open(root).unwrap();
    assert!(lib.list().is_empty());
}

#[tokio::test]
async fn info_has_urls() {
    let (_d, app) = setup();
    let (st, body) = send(&app, get("/api/info")).await;
    assert_eq!(st, StatusCode::OK);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert!(v["urls"].is_array());
    assert!(v["qr_svg"].as_str().unwrap().starts_with("<svg"));
}

#[tokio::test]
async fn spa_fallback() {
    let (_d, app) = setup();
    let res = app.clone().oneshot(get("/latihan/twinkle")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ct = res.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .to_string();
    assert!(ct.starts_with("text/html"), "content-type: {ct}");
}

#[tokio::test]
async fn api_not_swallowed() {
    let (_d, app) = setup();
    let res = app.clone().oneshot(get("/api/tidak-ada")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let ct = res.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .to_string();
    assert!(!ct.starts_with("text/html"));
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["error"], "tidak ditemukan");
}

#[tokio::test]
async fn json_routes_require_json_content_type() {
    let (_d, app) = setup();
    let body = json!({"title":"X","tab":"1","bpm":90,"keys":17}).to_string();
    for ct in ["text/plain", "application/x-www-form-urlencoded"] {
        let req = Request::post("/api/songs")
            .header(header::CONTENT_TYPE, ct)
            .body(Body::from(body.clone()))
            .unwrap();
        let (st, b) = send(&app, req).await;
        assert_eq!(st, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert!(serde_json::from_slice::<Value>(&b).unwrap()["error"].is_string());
    }
    let req = Request::post("/api/songs").body(Body::from(body)).unwrap();
    assert_eq!(send(&app, req).await.0, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let req = Request::put("/api/songs/twinkle")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(send(&app, req).await.0, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // application/json dengan charset tetap diterima.
    let req = Request::post("/api/songs")
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .body(Body::from(
            json!({"title":"Z","tab":"1","bpm":90,"keys":17}).to_string(),
        ))
        .unwrap();
    assert_eq!(send(&app, req).await.0, StatusCode::CREATED);
}

#[tokio::test]
async fn foreign_host_is_rejected() {
    let (_d, app) = setup();
    for host in [
        "evil.example",
        "evil.example:8080",
        "127.0.0.1.evil.example",
    ] {
        let req = Request::get("/api/songs")
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap();
        let (st, b) = send(&app, req).await;
        assert_eq!(st, StatusCode::MISDIRECTED_REQUEST);
        assert!(serde_json::from_slice::<Value>(&b).unwrap()["error"].is_string());
    }
    for host in [
        "127.0.0.1:8080",
        "192.168.1.20:8080",
        "localhost:8080",
        "[::1]:8080",
    ] {
        let req = Request::get("/api/songs")
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap();
        assert_eq!(send(&app, req).await.0, StatusCode::OK);
    }
}
