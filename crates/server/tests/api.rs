use std::sync::Arc;
use std::time::Duration;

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
    assert!(
        song.audio[0].file.starts_with("backing.") && song.audio[0].file.ends_with(".mp3"),
        "unexpected file: {}",
        song.audio[0].file
    );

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
    assert!(
        song.audio[0].file.starts_with("backing.") && song.audio[0].file.ends_with(".wav"),
        "unexpected file: {}",
        song.audio[0].file
    );
}

#[tokio::test]
async fn audio_replace_removes_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let lib = Library::open(root.clone()).unwrap();
    let first = lib
        .save_audio("twinkle", AudioKind::Backing, "mp3", b"abc", None)
        .unwrap();
    let first_file = first.audio[0].file.clone();
    assert!(root.join("twinkle").join(&first_file).is_file());
    let second = lib
        .save_audio("twinkle", AudioKind::Backing, "wav", b"def", None)
        .unwrap();
    let second_file = second.audio[0].file.clone();
    assert!(!root.join("twinkle").join(&first_file).exists());
    assert!(root.join("twinkle").join(&second_file).is_file());
    assert!(lib.get("twinkle").unwrap().audio.len() == 1);
}

#[tokio::test]
async fn reupload_same_ext_changes_file_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let lib = Arc::new(Library::open(root.clone()).unwrap());
    let app = kalitune_server::app(lib);

    let first_bytes = b"RIFF-first-wav-payload".to_vec();
    let req1 = Request::post("/api/songs/twinkle/audio/backing")
        .header(header::CONTENT_TYPE, "audio/wav")
        .body(Body::from(first_bytes.clone()))
        .unwrap();
    let (st, body) = send(&app, req1).await;
    assert_eq!(st, StatusCode::OK);
    let song1: Song = serde_json::from_slice(&body).unwrap();
    let file1 = song1.audio[0].file.clone();
    assert!(root.join("twinkle").join(&file1).is_file());

    // Simulasikan keberadaan cache bergeser yang harus ikut bersih saat unggah ulang.
    let cache = root.join("twinkle/backing.shift+2.wav");
    std::fs::write(&cache, b"stale-shift-cache").unwrap();

    let second_bytes = b"RIFF-second-wav-payload-different".to_vec();
    let req2 = Request::post("/api/songs/twinkle/audio/backing")
        .header(header::CONTENT_TYPE, "audio/wav")
        .body(Body::from(second_bytes.clone()))
        .unwrap();
    let (st, body) = send(&app, req2).await;
    assert_eq!(st, StatusCode::OK);
    let song2: Song = serde_json::from_slice(&body).unwrap();
    let file2 = song2.audio[0].file.clone();

    assert_ne!(
        file1, file2,
        "unggah ulang harus menghasilkan nama file baru"
    );
    assert!(!root.join("twinkle").join(&file1).exists());
    assert!(root.join("twinkle").join(&file2).is_file());
    assert!(
        !cache.exists(),
        "cache bergeser harus dihapus saat unggah ulang"
    );

    let (st, served) = send(&app, get("/api/songs/twinkle/audio/backing")).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(served, second_bytes);
}

#[tokio::test]
async fn legacy_file_name_still_served() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let lib = Arc::new(Library::open(root.clone()).unwrap());

    // Simulasikan lagu Tahap 1 dengan nama file lama `backing.wav` (tanpa short-id).
    let legacy_bytes = b"RIFF-legacy-tahap1-wav".to_vec();
    std::fs::write(root.join("twinkle/backing.wav"), &legacy_bytes).unwrap();
    let mut song = lib.get("twinkle").unwrap();
    song.audio.push(kalitune_core::AudioTrack {
        kind: AudioKind::Backing,
        file: "backing.wav".into(),
        semitones: 0,
    });
    std::fs::write(root.join("twinkle/song.json"), song.to_json()).unwrap();

    let app = kalitune_server::app(lib);
    let (st, served) = send(&app, get("/api/songs/twinkle/audio/backing")).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(served, legacy_bytes);
}

#[tokio::test]
async fn audio_wrong_type() {
    let (_d, app) = setup();
    let (st, body) = send(
        &app,
        upload("/api/songs/twinkle/audio/backing", "text/plain", 10),
    )
    .await;
    assert_eq!(st, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "content_type_audio");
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
    let note_mutations: [fn(&mut Song); 4] = [
        |s| s.notes[0].beat = f64::NAN,
        |s| s.notes[0].dur = 0.0,
        |s| s.notes[0].dur = f64::INFINITY,
        |s| s.notes[0].beat = -1.0,
    ];
    for m in note_mutations {
        let mut s = base.clone();
        m(&mut s);
        assert_eq!(lib.put(&s), Err(LibError::InvalidNotes));
    }
    let mut bad_offset = base.clone();
    bad_offset.offset_sec = f64::INFINITY;
    assert_eq!(lib.put(&bad_offset), Err(LibError::InvalidOffset));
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
    assert_eq!(v["error"], "not found");
    assert_eq!(v["code"], "not_found");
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
        let v: Value = serde_json::from_slice(&b).unwrap();
        assert!(v["error"].is_string());
        assert_eq!(v["code"], "content_type_json");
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
        let v: Value = serde_json::from_slice(&b).unwrap();
        assert!(v["error"].is_string());
        assert_eq!(v["code"], "host_not_allowed");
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

/// Hasilkan file WAV PCM 16-bit mono 44100 Hz berisi gelombang sinus `freq_hz` selama 1 detik.
fn sine_wav(freq_hz: f64) -> Vec<u8> {
    let sample_rate: u32 = 44_100;
    let num_samples: u32 = sample_rate;
    let data_len: u32 = num_samples * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..num_samples {
        let t = f64::from(i) / f64::from(sample_rate);
        let sample = ((2.0 * std::f64::consts::PI * freq_hz * t).sin() * 16_000.0) as i16;
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

#[tokio::test]
async fn put_with_stale_rev_conflicts() {
    let (_d, app) = setup();
    let (st, body) = send(&app, get("/api/songs/twinkle")).await;
    assert_eq!(st, StatusCode::OK);
    let mut song: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(song.rev, 0);

    song.title = "Bintang Revisi 1".into();
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&song).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let saved: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(saved.rev, 1);

    // PUT lagi dengan rev 0 yang sudah basi -> 409 dengan pesan persis.
    song.title = "Bintang Basi".into();
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&song).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "conflict");
    assert_eq!(v["error"], "Song was modified elsewhere. Reload first.");
}

#[tokio::test]
async fn delete_audio_removes_track_and_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let lib = Arc::new(Library::open(root.clone()).unwrap());
    let app = kalitune_server::app(lib);

    let (st, body) = send(
        &app,
        upload("/api/songs/twinkle/audio/backing", "audio/mpeg", 100),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let uploaded: Song = serde_json::from_slice(&body).unwrap();
    let uploaded_file = uploaded.audio[0].file.clone();
    assert!(root.join("twinkle").join(&uploaded_file).is_file());
    // Simulasikan keberadaan file cache bergeser yang juga harus ikut terhapus.
    let cache = root.join("twinkle/backing.shift+3.wav");
    std::fs::write(&cache, b"cache").unwrap();

    let (st, body) = send(
        &app,
        Request::delete("/api/songs/twinkle/audio/backing")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let song: Song = serde_json::from_slice(&body).unwrap();
    assert!(song.audio.is_empty());
    assert!(!root.join("twinkle").join(&uploaded_file).exists());
    assert!(!cache.exists());

    // DELETE lagi -> 404
    let (st, _) = send(
        &app,
        Request::delete("/api/songs/twinkle/audio/backing")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn put_rejects_out_of_range_semitones() {
    let (_d, app) = setup();
    let (st, body) = send(
        &app,
        upload("/api/songs/twinkle/audio/backing", "audio/wav", 64),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let base: Song = serde_json::from_slice(&body).unwrap();

    for bad in [-13i8, 13i8] {
        let mut s = base.clone();
        s.audio[0].semitones = bad;
        let (st, body) = send(
            &app,
            json_req(
                "PUT",
                "/api/songs/twinkle",
                &serde_json::to_value(&s).unwrap(),
            ),
        )
        .await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "semitones={bad}");
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["code"], "bad_semitones");
        assert_eq!(v["error"], "semitones must be -12..12");
    }
}

#[tokio::test]
async fn put_ignores_invented_audio_tracks_and_filename_changes() {
    let (_d, app) = setup();
    let (st, body) = send(
        &app,
        upload("/api/songs/twinkle/audio/backing", "audio/wav", 64),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let mut song: Song = serde_json::from_slice(&body).unwrap();
    let expected_file = song.audio[0].file.clone();
    song.audio[0].file = "hacked.mp3".into();
    song.audio.push(kalitune_core::AudioTrack {
        kind: AudioKind::Original,
        file: "original.mp3".into(),
        semitones: 0,
    });

    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&song).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let saved: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(saved.audio.len(), 1);
    assert_eq!(saved.audio[0].kind, AudioKind::Backing);
    assert_eq!(saved.audio[0].file, expected_file);
    assert_eq!(saved.audio[0].semitones, 0);
}

#[tokio::test]
async fn pitch_shift_without_ffmpeg_is_422_and_keeps_song() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let lib = Arc::new(
        Library::open(root)
            .unwrap()
            .with_ffmpeg(r"C:\no\such\ffmpeg.exe"),
    );
    let app = kalitune_server::app(lib);

    let orig_wav = sine_wav(440.0);
    let req = Request::post("/api/songs/twinkle/audio/backing")
        .header(header::CONTENT_TYPE, "audio/wav")
        .body(Body::from(orig_wav.clone()))
        .unwrap();
    let (st, body) = send(&app, req).await;
    assert_eq!(st, StatusCode::OK);
    let mut song: Song = serde_json::from_slice(&body).unwrap();
    let rev_before = song.rev;

    song.audio[0].semitones = 2;
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&song).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "pitch_shift_failed");
    assert_eq!(v["detail"], "no_ffmpeg");
    let err = v["error"].as_str().unwrap();
    assert_eq!(err, "Audio pitch shift failed: ffmpeg not found");

    let (st, body) = send(&app, get("/api/songs/twinkle")).await;
    assert_eq!(st, StatusCode::OK);
    let after: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(after.audio[0].semitones, 0);
    assert_eq!(after.rev, rev_before);

    let (st, audio) = send(&app, get("/api/songs/twinkle/audio/backing")).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(audio, orig_wav);
}

#[tokio::test]
#[ignore = "membutuhkan ffmpeg dengan filter rubberband di PATH"]
async fn pitch_shift_with_ffmpeg() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let lib = Arc::new(Library::open(root.clone()).unwrap());
    let app = kalitune_server::app(lib);

    let orig_wav = sine_wav(440.0);
    let req = Request::post("/api/songs/twinkle/audio/backing")
        .header(header::CONTENT_TYPE, "audio/wav")
        .body(Body::from(orig_wav.clone()))
        .unwrap();
    let (st, body) = send(&app, req).await;
    assert_eq!(st, StatusCode::OK);
    let mut song: Song = serde_json::from_slice(&body).unwrap();

    song.audio[0].semitones = 12;
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&song).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let saved: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(saved.audio[0].semitones, 12);

    let cache_plus12 = root.join("twinkle/backing.shift+12.wav");
    assert!(cache_plus12.is_file());

    let (st, shifted_bytes) = send(&app, get("/api/songs/twinkle/audio/backing")).await;
    assert_eq!(st, StatusCode::OK);
    assert_ne!(shifted_bytes, orig_wav);

    // Range request tetap berfungsi untuk file cache bergeser.
    let range_req = Request::get("/api/songs/twinkle/audio/backing")
        .header(header::RANGE, "bytes=0-15")
        .body(Body::empty())
        .unwrap();
    let (st, part) = send(&app, range_req).await;
    assert_eq!(st, StatusCode::PARTIAL_CONTENT);
    assert_eq!(part.len(), 16);

    // Ubah ke -2: cache +12 dihapus, cache -2 dibuat.
    let mut song2 = saved;
    song2.audio[0].semitones = -2;
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&song2).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let saved2: Song = serde_json::from_slice(&body).unwrap();
    assert!(!cache_plus12.exists());
    let cache_minus2 = root.join("twinkle/backing.shift-2.wav");
    assert!(cache_minus2.is_file());

    // Ubah ke 0: cache -2 dihapus, GET kembali menyajikan file asli.
    let mut song3 = saved2;
    song3.audio[0].semitones = 0;
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&song3).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let saved3: Song = serde_json::from_slice(&body).unwrap();
    assert!(!cache_minus2.exists());
    let (st, back_bytes) = send(&app, get("/api/songs/twinkle/audio/backing")).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(back_bytes, orig_wav);

    // Geser lagi ke +1 lalu ganti file asli lewat upload -> cache lama ikut dihapus, semitones kembali 0.
    let mut song4 = saved3;
    song4.audio[0].semitones = 1;
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&song4).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let saved4: Song = serde_json::from_slice(&body).unwrap();
    let cache_plus1 = root.join("twinkle/backing.shift+1.wav");
    assert!(cache_plus1.is_file());

    let req = Request::post("/api/songs/twinkle/audio/backing")
        .header(header::CONTENT_TYPE, "audio/wav")
        .body(Body::from(orig_wav.clone()))
        .unwrap();
    let (st, body) = send(&app, req).await;
    assert_eq!(st, StatusCode::OK);
    let replaced: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(replaced.audio[0].semitones, 0);
    assert_ne!(replaced.audio[0].file, saved4.audio[0].file);
    assert!(replaced.rev > saved4.rev);
    assert!(!cache_plus1.exists());
    assert!(!root.join("twinkle").join(&saved4.audio[0].file).exists());
    assert!(root.join("twinkle").join(&replaced.audio[0].file).is_file());

    let (st, back_bytes) = send(&app, get("/api/songs/twinkle/audio/backing")).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(back_bytes, orig_wav);
}

#[tokio::test]
async fn oversize_upload_is_json_413() {
    let (_d, app) = setup();
    let (st, body) = send(
        &app,
        upload(
            "/api/songs/twinkle/audio/backing",
            "audio/mpeg",
            50 * 1024 * 1024 + 1,
        ),
    )
    .await;
    assert_eq!(st, StatusCode::PAYLOAD_TOO_LARGE);
    let v: Value = serde_json::from_slice(&body).expect("413 body must be JSON");
    assert_eq!(v["code"], "too_large");
    assert_eq!(v["error"], "File too large (max 50 MB)");
}

#[tokio::test]
async fn missing_asset_with_extension_is_404() {
    let (_d, app) = setup();
    let (st, _) = send(&app, get("/pkg/nope.wasm")).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn post_to_spa_route_is_405() {
    let (_d, app) = setup();
    let req = Request::post("/latihan/twinkle")
        .body(Body::empty())
        .unwrap();
    let (st, _) = send(&app, req).await;
    assert_eq!(st, StatusCode::METHOD_NOT_ALLOWED);

    let head = Request::head("/latihan/twinkle")
        .body(Body::empty())
        .unwrap();
    let (st, body) = send(&app, head).await;
    assert_eq!(st, StatusCode::OK);
    assert!(body.is_empty());
}

async fn next_sse_json(body: &mut Body) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    let mut buf = String::new();
    loop {
        if let Some(idx) = buf.find("\n\n") {
            let block = buf[..idx].to_string();
            buf.drain(..idx + 2);
            let data: Vec<&str> = block
                .lines()
                .filter_map(|line| line.strip_prefix("data:"))
                .map(str::trim_start)
                .collect();
            if !data.is_empty() {
                return serde_json::from_str(&data.join("\n")).expect("SSE data harus JSON valid");
            }
            continue;
        }
        let frame = tokio::time::timeout_at(deadline, body.frame())
            .await
            .expect("timeout menunggu frame SSE")
            .expect("stream SSE berakhir terlalu cepat")
            .expect("error membaca frame SSE");
        if let Ok(bytes) = frame.into_data() {
            let chunk = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
            buf.push_str(&chunk);
        }
    }
}

#[tokio::test]
async fn events_stream_receives_open() {
    let (_d, app) = setup();
    let res = app.clone().oneshot(get("/api/events")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ct = res.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .to_string();
    assert!(ct.starts_with("text/event-stream"), "content-type: {ct}");
    let mut body = res.into_body();

    let (st, play_body) = send(
        &app,
        json_req("POST", "/api/play", &json!({"id": "twinkle"})),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    assert!(play_body.is_empty());

    let ev = next_sse_json(&mut body).await;
    assert_eq!(ev, json!({"type": "open", "id": "twinkle"}));
}

#[tokio::test]
async fn play_unknown_id_404() {
    let (_d, app) = setup();
    let (st, body) = send(
        &app,
        json_req("POST", "/api/play", &json!({"id": "tidak-ada"})),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert!(v["error"].is_string());

    // id tidak valid -> 400
    let (st, _) = send(
        &app,
        json_req("POST", "/api/play", &json!({"id": "../etc"})),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // tanpa Content-Type: application/json -> 415
    let req = Request::post("/api/play")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(json!({"id": "twinkle"}).to_string()))
        .unwrap();
    let (st, _) = send(&app, req).await;
    assert_eq!(st, StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

#[tokio::test]
async fn put_emits_changed_with_rev() {
    let (_d, app) = setup();
    let res = app.clone().oneshot(get("/api/events")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let mut body = res.into_body();

    let (st, song_bytes) = send(&app, get("/api/songs/twinkle")).await;
    assert_eq!(st, StatusCode::OK);
    let mut song: Song = serde_json::from_slice(&song_bytes).unwrap();
    song.title = "Twinkle Baru".into();

    let (st, saved_bytes) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&song).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let saved: Song = serde_json::from_slice(&saved_bytes).unwrap();
    assert_eq!(saved.rev, 1);

    let ev = next_sse_json(&mut body).await;
    assert_eq!(
        ev,
        json!({"type": "changed", "id": "twinkle", "rev": saved.rev})
    );
}

#[tokio::test]
async fn events_emitted_for_create_audio_and_delete() {
    let (_d, app) = setup();
    let res = app.clone().oneshot(get("/api/events")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let mut body = res.into_body();

    // 1. POST /api/songs -> Changed
    let new = json!({"title": "Lagu Uji", "tab": "1 2 3", "bpm": 90, "keys": 17});
    let (st, created_bytes) = send(&app, json_req("POST", "/api/songs", &new)).await;
    assert_eq!(st, StatusCode::CREATED);
    let created: Song = serde_json::from_slice(&created_bytes).unwrap();
    let ev = next_sse_json(&mut body).await;
    assert_eq!(
        ev,
        json!({"type": "changed", "id": created.id, "rev": created.rev})
    );

    // 2. POST audio upload -> Changed with bumped rev
    let (st, uploaded_bytes) = send(
        &app,
        upload(
            &format!("/api/songs/{}/audio/backing", created.id),
            "audio/mpeg",
            64,
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let uploaded: Song = serde_json::from_slice(&uploaded_bytes).unwrap();
    assert!(uploaded.rev > created.rev);
    let ev = next_sse_json(&mut body).await;
    assert_eq!(
        ev,
        json!({"type": "changed", "id": created.id, "rev": uploaded.rev})
    );

    // 3. DELETE audio -> Changed with bumped rev
    let (st, del_audio_bytes) = send(
        &app,
        Request::delete(format!("/api/songs/{}/audio/backing", created.id))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let del_audio: Song = serde_json::from_slice(&del_audio_bytes).unwrap();
    assert!(del_audio.rev > uploaded.rev);
    let ev = next_sse_json(&mut body).await;
    assert_eq!(
        ev,
        json!({"type": "changed", "id": created.id, "rev": del_audio.rev})
    );

    // 4. DELETE song -> Deleted
    let (st, _) = send(
        &app,
        Request::delete(format!("/api/songs/{}", created.id))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let ev = next_sse_json(&mut body).await;
    assert_eq!(ev, json!({"type": "deleted", "id": created.id}));
}

#[tokio::test]
async fn events_and_play_enforced_by_host_guard() {
    let (_d, app) = setup();
    let req = Request::get("/api/events")
        .header(header::HOST, "evil.example")
        .body(Body::empty())
        .unwrap();
    let (st, _) = send(&app, req).await;
    assert_eq!(st, StatusCode::MISDIRECTED_REQUEST);

    let req = Request::post("/api/play")
        .header(header::HOST, "evil.example")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"id": "twinkle"}).to_string()))
        .unwrap();
    let (st, _) = send(&app, req).await;
    assert_eq!(st, StatusCode::MISDIRECTED_REQUEST);
}

#[tokio::test]
async fn audio_upload_and_delete_rev_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let lib = Arc::new(Library::open(root.clone()).unwrap());
    let app = kalitune_server::app(lib);

    // Ambil lagu awal (rev 0), lalu ubah lewat PUT agar rev menjadi 1.
    let (st, body) = send(&app, get("/api/songs/twinkle")).await;
    assert_eq!(st, StatusCode::OK);
    let mut song: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(song.rev, 0);

    song.title = "Diubah Tab A".into();
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&song).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let after_put: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(after_put.rev, 1);

    // Unggah audio dengan rev basi (0) -> 409 dan tidak ada file audio tertulis.
    let (st, body) = send(
        &app,
        upload("/api/songs/twinkle/audio/backing?rev=0", "audio/wav", 64),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "conflict");
    assert_eq!(v["error"], "Song was modified elsewhere. Reload first.");
    let (_, body) = send(&app, get("/api/songs/twinkle")).await;
    let check: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(check.rev, 1);
    assert_eq!(check.title, "Diubah Tab A");
    assert!(check.audio.is_empty());
    let files: Vec<String> = std::fs::read_dir(root.join("twinkle"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(files, vec!["song.json"]);

    // Unggah audio dengan rev benar (1) -> OK, rev naik ke 2.
    let (st, body) = send(
        &app,
        upload("/api/songs/twinkle/audio/backing?rev=1", "audio/wav", 64),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let uploaded: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(uploaded.rev, 2);
    assert_eq!(uploaded.audio.len(), 1);
    let uploaded_file = uploaded.audio[0].file.clone();
    assert!(root.join("twinkle").join(&uploaded_file).is_file());

    // Hapus audio dengan rev basi (1) -> 409, audio tetap ada di disk dan song.json.
    let (st, body) = send(
        &app,
        Request::delete("/api/songs/twinkle/audio/backing?rev=1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "conflict");
    assert_eq!(v["error"], "Song was modified elsewhere. Reload first.");
    assert!(root.join("twinkle").join(&uploaded_file).is_file());
    let (_, body) = send(&app, get("/api/songs/twinkle")).await;
    let still_there: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(still_there.rev, 2);
    assert_eq!(still_there.audio.len(), 1);

    // Hapus audio dengan rev benar (2) -> OK, rev naik ke 3 dan file terhapus.
    let (st, body) = send(
        &app,
        Request::delete("/api/songs/twinkle/audio/backing?rev=2")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let deleted: Song = serde_json::from_slice(&body).unwrap();
    assert_eq!(deleted.rev, 3);
    assert!(deleted.audio.is_empty());
    assert!(!root.join("twinkle").join(&uploaded_file).exists());
}

#[tokio::test]
async fn error_codes_on_not_found_bad_id_empty_title_and_bad_rev() {
    let (_d, app) = setup();

    let (st, body) = send(&app, get("/api/songs/does-not-exist")).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "not_found");

    let (st, body) = send(&app, get("/api/songs/BAD_ID")).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "bad_id");

    let (st, body) = send(
        &app,
        json_req(
            "POST",
            "/api/songs",
            &json!({"title": "   ", "tab": "1 2 3", "bpm": 100, "keys": 17}),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "empty_title");

    let (st, body) = send(
        &app,
        upload(
            "/api/songs/twinkle/audio/backing?rev=notanumber",
            "audio/wav",
            16,
        ),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "bad_rev");
}

#[tokio::test]
async fn song_validation_and_json_error_codes() {
    let (_d, app) = setup();

    // invalid_json on malformed body
    let req = Request::post("/api/songs")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{not valid json"))
        .unwrap();
    let (st, body) = send(&app, req).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "invalid_json");

    // invalid_bpm on create
    let (st, body) = send(
        &app,
        json_req(
            "POST",
            "/api/songs",
            &json!({"title": "Bad BPM", "tab": "1 2", "bpm": 500, "keys": 17}),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "invalid_bpm");

    // invalid_keys on create
    let (st, body) = send(
        &app,
        json_req(
            "POST",
            "/api/songs",
            &json!({"title": "Bad Keys", "tab": "1 2", "bpm": 100, "keys": 12}),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let v: Value = serde_json::from_slice(&body).unwrap();
    // parse_tab with keys=12 produces empty notes -> empty_tab; test invalid_keys via PUT below.
    assert_eq!(v["code"], "empty_tab");

    let (_, song_bytes) = send(&app, get("/api/songs/twinkle")).await;
    let base: Song = serde_json::from_slice(&song_bytes).unwrap();

    // invalid_keys on PUT
    let mut bad_keys = base.clone();
    bad_keys.keys = 12;
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&bad_keys).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "invalid_keys");

    // invalid_notes on PUT
    let mut bad_notes = base.clone();
    bad_notes.notes[0].dur = 0.0;
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&bad_notes).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "invalid_notes");

    // unsupported_format on PUT includes numeric format field
    let mut bad_fmt = base.clone();
    bad_fmt.format = 2;
    let (st, body) = send(
        &app,
        json_req(
            "PUT",
            "/api/songs/twinkle",
            &serde_json::to_value(&bad_fmt).unwrap(),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["code"], "unsupported_format");
    assert_eq!(v["format"], 2);
}
