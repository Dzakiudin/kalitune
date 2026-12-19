# KaliTune Tahap 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Membangun `kalitune`, satu program Rust di laptop yang menyimpan perpustakaan lagu dan menyajikan pemutar Latihan kalimba not jatuh ke HP lewat Wi-Fi lokal. Isinya setara versi HTML, ditambah setelan per bilah, iringan audio, loop A–B, dan tempo bertahap.

**Architecture:** Workspace Cargo dengan tiga crate. `kalitune-core` berisi semua logika murni (model lagu, tata letak bilah, tab angka, geometri kalibrasi, transport/penjadwal not) dan diuji di native. `kalitune-server` (biner `kalitune`) berisi axum: API perpustakaan berbasis folder, alamat LAN + QR, dan file web yang di-embed. `kalitune-web` adalah Leptos CSR ke WASM (dibangun dengan trunk) yang menggambar ke canvas 2D dan memakai `kalitune-core` yang sama.

**Tech Stack:** Rust 1.100 (edition 2024), axum + tokio, serde/serde_json, rust-embed, qrcode, local-ip-address, tempfile (test), tower (test), Leptos CSR + web-sys + gloo-net, trunk, target `wasm32-unknown-unknown`.

**Spec:** `docs/superpowers/specs/2026-12-19-kalitune-design.md`. Plan ini hanya mencakup Tahap 1. Tahap 2 (Studio/editor) dan Tahap 3 (konverter) akan punya plan sendiri.

## Global Constraints

- Hanya jaringan lokal: server bind `0.0.0.0:8080` (port bisa diganti dengan `--port`), tanpa login, tanpa akses internet.
- Kunci C saja, tata letak 17 bilah dan 10 bilah persis seperti versi HTML (lihat Task 2).
- Format tab angka sama dengan versi HTML: `1`–`7`; `°`/`'`/`*` = satu titik oktaf atas (boleh diulang); `:x` = durasi x ketukan; `-` atau `0` = jeda; `(1 3 5)` = akor; `|` diabaikan.
- `song.json` punya `format: 1`. Not disimpan sebagai pitch MIDI (C4 = 60), bukan nomor bilah.
- Tidak ada service worker atau Wake Lock (alamat LAN pakai HTTP). Layar dijaga menyala dengan video senyap yang diputar berulang.
- Audio iringan diputar dengan `playbackRate` dan `preservesPitch = true`. Posisi not mengikuti `currentTime` audio, toleransi sinkron ≤ 50 ms.
- Teks antarmuka berbahasa Indonesia.
- Perpustakaan default di `%USERPROFILE%\Documents\KaliTune\library` (bisa diganti dengan `--library <dir>`).

## Review Focus

1. Tab berisi not yang tidak ada di kalimba (misalnya `5°` di 10 bilah) → not dilewati dan dihitung, tidak pernah panic (Task 3).
2. `song.json` rusak atau folder asing di perpustakaan → lagu itu dilewati dengan log, daftar lagu tetap tampil (Task 6).
3. ID lagu berisi `..`, `/`, atau `\` di URL API → ditolak 400, tidak pernah menyentuh file di luar perpustakaan (Task 6).
4. Tab browser di-background lalu kembali (dt besar) → tidak ada ledakan ratusan suara; maksimal 0,1 detik per frame (Task 5).
5. HP diputar atau ukuran layar berubah → kalibrasi tetap relatif ke tengah layar dan tidak ter-reset; nilai yang keluar batas dijepit (Task 4).

---

## File Structure

```
Cargo.toml                         workspace
.gitignore
README.md                          cara build & jalan
scripts/build.ps1                  trunk build lalu cargo build server
crates/core/src/lib.rs             re-export modul
crates/core/src/song.rs            Song, Note, NoteFlags, AudioTrack, JSON
crates/core/src/layout.rs          Tine, layout(17/10), tine_index, freq, label
crates/core/src/tab.rs             parse_tab, to_tab
crates/core/src/calib.rs           Calibration + geometri
crates/core/src/player.rs          Player (transport, mode tunggu, loop, ramp)
crates/core/src/presets.rs         5 lagu contoh bebas hak cipta
crates/server/src/main.rs          argumen CLI, startup, cetak alamat + QR
crates/server/src/lib.rs           pub mod library, api, net, assets; fn app()
crates/server/src/library.rs       Library (folder per lagu)
crates/server/src/api.rs           route /api/*
crates/server/src/net.rs           alamat LAN, QR (terminal + SVG)
crates/server/src/assets.rs        rust-embed web/dist + fallback SPA
crates/web/index.html, Trunk.toml
crates/web/src/main.rs             mount App
crates/web/src/app.rs              routing: daftar lagu / latihan
crates/web/src/api.rs              klien HTTP ke /api
crates/web/src/storage.rs          localStorage (kalibrasi, setelan)
crates/web/src/stage.rs            canvas: jalur, not jatuh, bilah, overlay kalibrasi
crates/web/src/audio.rs            synth kalimba (WebAudio) + iringan (HtmlAudioElement)
crates/web/src/practice.rs         halaman latihan: loop rAF, kontrol, keyboard/pointer
crates/web/src/calib_panel.rs      panel kalibrasi
crates/web/src/wake.rs             video senyap supaya layar tetap menyala
```

---

### Task 1: Workspace + model lagu

**Files:**
- Create: `Cargo.toml`, `.gitignore`, `crates/core/Cargo.toml`, `crates/core/src/lib.rs`, `crates/core/src/song.rs`
- Test: `crates/core/src/song.rs` (modul `tests`)

**Interfaces:**
- Produces:
  - `pub struct NoteFlags { pub snapped: bool, pub octave_moved: bool, pub transcribed: bool, pub edited: bool }` (Default, serde default per field)
  - `pub struct Note { pub beat: f64, pub dur: f64, pub pitch: u8, #[serde(default)] pub flags: NoteFlags }`
  - `pub enum AudioKind { Original, Backing }` (serde `"original"`/`"backing"`)
  - `pub struct AudioTrack { pub kind: AudioKind, pub file: String }`
  - `pub struct Song { pub format: u32, pub id: String, pub title: String, pub artist: String, pub bpm: f64, pub offset_sec: f64, pub keys: u8, pub notes: Vec<Note>, pub audio: Vec<AudioTrack> }`
  - `pub const FORMAT: u32 = 1;`
  - `impl Song { pub fn new(id: &str, title: &str, bpm: f64, keys: u8) -> Song; pub fn from_json(s: &str) -> Result<Song, SongError>; pub fn to_json(&self) -> String; pub fn sort_notes(&mut self); pub fn len_beats(&self) -> f64 }`
  - `pub enum SongError { Json(String), UnsupportedFormat(u32), Invalid(&'static str) }`
  - `pub struct SongSummary { pub id: String, pub title: String, pub artist: String, pub bpm: f64, pub keys: u8, pub notes: usize, pub has_audio: bool }` + `impl From<&Song> for SongSummary` (dipakai bersama server dan web)

- [ ] **Step 1:** `git init`, buat workspace (`members = ["crates/*"]`, `resolver = "3"`), `.gitignore` berisi `target/`, `crates/web/dist/`.
- [ ] **Step 2: Write failing tests** di `song.rs`:
  - `json_roundtrip`: `Song::new("twinkle","Twinkle",100.0,17)` + 2 not → `from_json(&to_json())` sama persis.
  - `rejects_future_format`: JSON dengan `"format":2` → `Err(SongError::UnsupportedFormat(2))`.
  - `rejects_bad_values`: `bpm: 0`, atau `keys: 12` → `Err(SongError::Invalid(_))`.
  - `missing_flags_default`: not tanpa field `flags` → `flags == NoteFlags::default()`.
  - `len_beats`: not `{beat:3, dur:2}` adalah yang terakhir → `len_beats() == 5.0`; lagu kosong → `0.0`.
- [ ] **Step 3:** Run `cargo test -p kalitune-core` → FAIL (belum ada implementasi).
- [ ] **Step 4:** Implementasi. `from_json` memvalidasi `format == FORMAT`, `bpm` di 20–300, `keys` ∈ {10, 17}, dan lalu memanggil `sort_notes` (urut berdasarkan `beat`, lalu `pitch`).
- [ ] **Step 5:** Run `cargo test -p kalitune-core` → PASS.
- [ ] **Step 6:** Commit `core: song model and JSON format v1`.

### Task 2: Tata letak bilah

**Files:**
- Create: `crates/core/src/layout.rs`

**Interfaces:**
- Produces:
  - `pub struct Tine { pub pitch: u8, pub digit: u8, pub dots: u8 }`
  - `pub fn layout(keys: u8) -> Option<&'static [Tine]>` urutan kiri → kanan
  - `pub fn tine_index(keys: u8, pitch: u8) -> Option<usize>`
  - `pub fn pitch_of(digit: u8, dots: u8) -> Option<u8>` = `60 + [0,2,4,5,7,9,11][digit-1] + 12*dots`, `None` jika digit di luar 1–7
  - `pub fn digit_dots(pitch: u8) -> Option<(u8, u8)>` kebalikannya; `None` untuk not kromatis atau di bawah C4
  - `pub fn freq(pitch: u8) -> f64` = `440 * 2^((pitch-69)/12)`

Data tata letak (digit, titik), kiri → kanan:
- 17: `2²,7¹,5¹,3¹,1¹,6,4,2,1,3,5,7,2¹,4¹,6¹,1²,3²`
- 10: `3¹,1¹,6,4,2,1,3,5,7,2¹`

- [ ] **Step 1: Failing tests:** `layout(17).len()==17`, `[8].pitch==60`, `[0]==Tine{pitch:86,digit:2,dots:2}`, `[16].pitch==88`; `layout(10)[5].pitch==60`, `[0].pitch==76`; `layout(12)==None`; `tine_index(17,79)==Some(2)`; `tine_index(10,79)==None`; `digit_dots(61)==None`; `digit_dots(72)==Some((1,1))`; `(freq(69)-440.0).abs()<1e-9`; `(freq(60)-261.6256).abs()<1e-3`.
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement (array `static`). **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `core: kalimba tine layouts`.

### Task 3: Tab angka (parse + ekspor)

**Files:**
- Create: `crates/core/src/tab.rs`

**Interfaces:**
- Consumes: `Note`, `pitch_of`, `digit_dots`, `tine_index` (Task 1–2)
- Produces:
  - `pub struct TabParse { pub notes: Vec<Note>, pub len_beats: f64, pub missing: usize }`
  - `pub fn parse_tab(src: &str, keys: u8) -> TabParse`
  - `pub fn to_tab(notes: &[Note]) -> (String, usize)` (string tab, jumlah not yang tidak bisa ditulis)

Aturan parse (sama dengan versi HTML): token = `\([^)]*\)` atau deretan non-spasi tanpa `|`. Pisah `body:dur`; `dur` yang tidak valid atau ≤ 0 menjadi 1. `body` berisi hanya `-` → jeda sepanjang jumlah `-` (dikali `dur` jika ada). Not = `[1-7][°'*]*`. Not yang tidak ada di `layout(keys)` → `missing += 1` dan dilewati. Token tanpa not (misalnya `0`) = jeda `dur`. Waktu maju `dur` per token.

Aturan ekspor: kelompokkan not dengan `beat` yang sama menjadi satu token (akor dalam kurung, urut pitch naik). Durasi token = selisih ke beat kelompok berikutnya; celah lebih dari durasi not ditulis sebagai `-`. Tulis `:x` hanya jika ≠ 1 (format angka terpendek: `2`, `0.5`, `1.5`). Titik ditulis `°`. Not kromatis dihitung dan dilewati.

- [ ] **Step 1: Failing tests:**
  - `twinkle`: `parse_tab("1 1 5 5 6 6 5:2",17)` → pitch `[60,60,67,67,69,69,67]`, beat `[0,1,2,3,4,5,6]`, not terakhir `dur==2`, `len_beats==8`, `missing==0`.
  - `chord_rest_octave`: `"(1 3 5):2 - 1°"` → tiga not di beat 0 dengan dur 2 (pitch 60, 64, 67), lalu not pitch 72 di beat 3, `len_beats==4`.
  - `zero_rest_two_dots`: `"0 1''"` → satu not pitch 84 di beat 1.
  - `bars_ignored`: `"1 | 2"` sama dengan `"1 2"`.
  - `missing_on_ten`: `parse_tab("5° 1",10)` → `missing==1`, satu not (pitch 60) di beat 1.
  - `garbage_no_panic`: `parse_tab("abc :: ((( 9 ):x",17)` → tidak panic, `notes` kosong.
  - `roundtrip`: `to_tab(&parse_tab("1 (1 3) - 5:2",17).notes).0 == "1 (1 3) - 5:2"`.
  - `export_chromatic`: not pitch 61 → `to_tab(..).1 == 1`.
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement (crate `regex` tidak dipakai; scanner manual cukup). **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `core: numbered tab parser and exporter`.

### Task 4: Geometri kalibrasi

**Files:**
- Create: `crates/core/src/calib.rs`

**Interfaces:**
- Consumes: `layout` (Task 2)
- Produces:
  - `pub struct Calibration { pub keys: u8, pub cx: f64, pub w: f64, pub hy: f64, pub tw: f64, pub ppb: f64, pub flip: bool, pub ppm: f64, pub mm_tot: f64, pub mm_tine: f64, #[serde(default)] pub tine_dx: Vec<f64> }`. Semua dalam px CSS, kecuali `tw` (persen lebar jalur), `ppm` (px per mm), dan `mm_*`. `cx` = geser dari tengah stage, `hy` = jarak garis petik dari bawah, `tine_dx[i]` = geser per bilah.
  - `impl Calibration { pub fn default_for(stage_w: f64, stage_h: f64, keys: u8) -> Self; pub fn pitch_px(&self) -> f64; pub fn lane_x(&self, i: usize, stage_w: f64) -> f64; pub fn lane_w(&self) -> f64; pub fn hit_y(&self, stage_h: f64) -> f64; pub fn lane_at(&self, x: f64, stage_w: f64) -> Option<usize>; pub fn apply_mm(&mut self) -> bool; pub fn clamp(&mut self, stage_w: f64, stage_h: f64) }`

Nilai default (dari versi HTML): `w = min(stage_w*0.94, keys*46)`, `cx = 0`, `hy = round(stage_h*0.3)`, `tw = 70`, `ppb = 110`, `flip = false`, `ppm = 3.78`, `mm_tot = 130`, `mm_tine = 6`, `tine_dx = vec![0; keys]`.

Rumus: `pitch_px = w/keys`; `lane_x(i) = stage_w/2 + cx - w/2 + pitch_px*(j+0.5) + tine_dx[i]` dengan `j = if flip {keys-1-i} else {i}`. `lane_w = pitch_px*tw/100`. `hit_y = stage_h - hy`. `apply_mm`: jika `mm_tot > mm_tine > 0`, maka `p = (mm_tot-mm_tine)/(keys-1)`, `w = p*keys*ppm`, `tw = clamp(round(mm_tine/p*100), 30, 100)`, kembalikan true; selain itu false tanpa mengubah apa pun. `clamp`: `hy` di [20, stage_h-40], `w` di [60, stage_w*3], `tine_dx.resize(keys, 0)`.

- [ ] **Step 1: Failing tests:**
  - `lane_positions`: keys 17, `w=170`, `cx=0`, stage 400 → `lane_x(0)==120`, `lane_x(16)==280`, `lane_x(8)==200`.
  - `flip`: `flip=true` → `lane_x(0)==280`.
  - `per_tine_offset`: `tine_dx[0]=3` → `lane_x(0)==123`.
  - `lane_at`: `lane_at(121,400)==Some(0)`, `lane_at(50,400)==None`.
  - `apply_mm`: keys 17, `ppm=4`, `mm_tot=130`, `mm_tine=6` → `w≈527.0` (±0.01), `tw==77`; `mm_tine=0` → `false`, tidak berubah.
  - `rotate_keeps_center`: kalibrasi default untuk 800×400, lalu `clamp(400,800)` → `cx` dan `w` tidak berubah, `hy` tetap di dalam batas.
  - `serde_old_without_tine_dx`: JSON tanpa `tine_dx` → parse OK, lalu setelah `clamp` panjangnya 17.
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement. **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `core: calibration geometry with per-tine offsets`.

### Task 5: Player (transport, mode tunggu, loop A–B, tempo bertahap)

**Files:**
- Create: `crates/core/src/player.rs`

**Interfaces:**
- Consumes: `Song`, `Note` (Task 1)
- Produces:
  - `pub enum Mode { Run, Wait }`
  - `pub struct Ramp { pub step: f64, pub max: f64 }` (kenaikan `speed` tiap putaran loop)
  - `pub struct Player { pub beat: f64, pub mode: Mode, pub speed: f64, pub waiting: bool, pub loop_ab: Option<(f64, f64)>, pub ramp: Option<Ramp>, /* private: next, granted */ }`
  - `impl Player { pub fn new(lead_beats: f64) -> Self; pub fn restart(&mut self, lead_beats: f64); pub fn seek(&mut self, song: &Song, beat: f64); pub fn advance(&mut self, song: &Song, d_beats: f64) -> Vec<usize>; pub fn release(&mut self) -> bool; pub fn sync_to(&mut self, song: &Song, target: f64) -> Vec<usize>; pub fn ended(&self, song: &Song) -> bool; pub fn next_beat(&self, song: &Song) -> Option<f64> }`
  - `pub fn beats_for(dt_sec: f64, bpm: f64, speed: f64) -> f64` = `min(dt_sec, 0.1) * bpm / 60 * speed`
  - `pub fn audio_beat(t_sec: f64, offset_sec: f64, latency_sec: f64, bpm: f64) -> f64` = `(t_sec - offset_sec - latency_sec) * bpm / 60`

`advance` mengembalikan indeks not (ke `song.notes`) yang terlewati, dikelompokkan per beat. Di `Mode::Wait`, `advance` berhenti tepat di beat kelompok berikutnya dan `waiting = true` sampai `release()` (yang mengembalikan true jika memang sedang menunggu). `advance` berikutnya membunyikan kelompok itu. Dengan `loop_ab = Some((a, b))`: saat `beat >= b`, `seek(a)`, dan jika ada `ramp`, `speed = min(speed + step, max)`. `sync_to`: jika `target < beat` atau `target - beat > 1.0`, lakukan `seek(target)` dan kembalikan kosong; selain itu sama dengan `advance(target - beat)`. Di `Mode::Wait`, audio dijeda oleh pemanggil saat `waiting`.

- [ ] **Step 1: Failing tests** (lagu: not beat 0, 1, 1 (akor), 3):
  - `run_mode_hits`: `new(0)`, `advance(1.5)` → `[0,1,2]`; `advance(2)` → `[3]`.
  - `wait_mode_stops`: Mode::Wait, `new(0)`, `advance(5)` → `[]`, `beat == 0.0`, `waiting == true`. Setelah `release()==true`, `advance(0.01)` → `[0]`. Lalu `advance(5)` → `[]` dengan `beat==1.0` dan `waiting`.
  - `release_when_not_waiting`: `release()==false`.
  - `loop_and_ramp`: `loop_ab=Some((0.0,2.0))`, `ramp=Some(Ramp{step:0.1,max:1.2})`, `speed=1.0`, lalu `advance(2.5)` → `beat < 2.0` dan `speed==1.1`. Setelah 3 putaran lagi, `speed==1.2` (tidak lebih).
  - `seek_skips_past_notes`: `seek(1.5)`, lalu `advance(0.1)` → `[]`, dan `next_beat()==Some(3.0)`.
  - `big_dt_capped`: `beats_for(5.0,120.0,1.0)==0.2`.
  - `sync_jump_no_burst`: `sync_to(song, 3.5)` dari beat 0 → `[]` (lompat, bukan ledakan suara), `beat==3.5`.
  - `audio_beat_formula`: `audio_beat(2.0,0.5,0.0,120.0)==3.0`.
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement. **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `core: player with wait mode, A-B loop and tempo ramp`.

### Task 6: Perpustakaan lagu + API

**Files:**
- Create: `crates/core/src/presets.rs`, `crates/server/Cargo.toml`, `crates/server/src/lib.rs`, `crates/server/src/library.rs`, `crates/server/src/api.rs`
- Test: `crates/server/tests/api.rs`

**Interfaces:**
- Consumes: `Song`, `parse_tab` (Task 1, 3)
- Produces:
  - `kalitune_core::presets::presets() -> Vec<Song>`: 5 lagu versi HTML dengan id `twinkle`, `ode-to-joy`, `happy-birthday`, `jingle-bells`, `latihan-akor` (tab persis sama dengan versi HTML).
  - `pub fn valid_id(id: &str) -> bool`: `[a-z0-9-]{1,64}`.
  - `pub struct Library { root: PathBuf }` dengan `pub fn open(root: PathBuf) -> io::Result<Library>` (membuat folder; jika kosong, isi dengan presets), `pub fn list(&self) -> Vec<SongSummary>`, `pub fn get(&self, id: &str) -> Result<Song, LibError>`, `pub fn put(&self, song: &Song) -> Result<(), LibError>` (tulis ke `song.json.tmp` lalu rename), `pub fn create_from_tab(&self, title: &str, tab: &str, bpm: f64, keys: u8) -> Result<Song, LibError>` (id = slug judul, ditambah `-2`, `-3`, ... jika sudah ada), `pub fn delete(&self, id: &str) -> Result<(), LibError>`, `pub fn save_audio(&self, id: &str, kind: AudioKind, ext: &str, bytes: &[u8]) -> Result<Song, LibError>`, `pub fn audio_path(&self, id: &str, kind: AudioKind) -> Result<PathBuf, LibError>`.
  - `SongSummary` dari `kalitune-core` (Task 1).
  - `pub enum LibError { BadId, NotFound, Invalid(String), Io(String) }` → status HTTP 400 / 404 / 422 / 500.
  - `pub fn app(lib: Arc<Library>) -> axum::Router` (di `lib.rs`; Task 7 menambah aset dan info).

Route:
| Method | Path | Isi |
|---|---|---|
| GET | `/api/songs` | `Vec<SongSummary>` urut judul |
| POST | `/api/songs` | body `{title, tab, bpm, keys}` → 201 `Song` |
| GET / PUT / DELETE | `/api/songs/{id}` | `Song` / body `Song` (id harus sama) / 204 |
| POST | `/api/songs/{id}/audio/{kind}` | body mentah, header `Content-Type` audio/mpeg, audio/mp4, audio/wav, atau audio/ogg → `Song`. Batas 50 MB. |
| GET | `/api/songs/{id}/audio/{kind}` | file audio, mendukung header `Range` (pakai `tower-http` ServeFile) |

- [ ] **Step 1: Failing tests** (`tempfile::tempdir`, `tower::ServiceExt::oneshot`):
  - `seeds_presets`: perpustakaan kosong → `GET /api/songs` berisi 5 lagu.
  - `create_get_put_delete`: POST `{title:"Lagu Saya",tab:"1 2 3",bpm:90,keys:17}` → 201 dengan id `lagu-saya`; POST kedua dengan judul yang sama → id `lagu-saya-2`; GET → 3 not; PUT dengan judul diubah → GET mengembalikan judul baru; DELETE → 204, lalu GET → 404.
  - `bad_id_rejected`: GET `/api/songs/..%2Fetc` dan `/api/songs/A_B` → 400.
  - `corrupt_song_skipped`: tulis `{` ke `<root>/rusak/song.json` dan buat folder `kosong/` tanpa file → `GET /api/songs` tetap 200 dengan 5 lagu.
  - `empty_tab_rejected`: POST dengan `tab:"abc"` → 422.
  - `audio_upload_and_range`: POST 1000 byte ke `/audio/backing` dengan `audio/mpeg` → `Song.audio` berisi backing `backing.mp3`; GET dengan `Range: bytes=0-9` → 206, 10 byte.
  - `audio_wrong_type`: `Content-Type: text/plain` → 415.
- [ ] **Step 2:** Run `cargo test -p kalitune-server` → FAIL. **Step 3:** Implement. **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `server: song library and REST API`.

### Task 7: Biner `kalitune`: alamat LAN, QR, aset web

**Files:**
- Create: `crates/server/src/main.rs`, `crates/server/src/net.rs`, `crates/server/src/assets.rs`
- Modify: `crates/server/src/lib.rs` (`app` menambah `/api/info` dan fallback aset)

**Interfaces:**
- Produces:
  - `pub fn lan_urls(port: u16) -> Vec<String>`: `http://<ipv4>:<port>` untuk setiap IPv4 privat (10/8, 172.16/12, 192.168/16), yang pertama diutamakan.
  - `pub fn qr_svg(text: &str) -> String`, `pub fn qr_terminal(text: &str) -> String` (karakter blok Unicode)
  - `GET /api/info` → `{ "urls": [..], "qr_svg": "<svg…>" }`
  - `assets::serve(path)`: file dari `crates/web/dist` yang di-embed (rust-embed); path yang tidak dikenal (bukan `/api/`) → `index.html`; jika dist kosong → halaman teks "Tampilan web belum dibangun, jalankan scripts/build.ps1".
  - CLI: `kalitune [--port 8080] [--library <dir>]` (clap derive).

- [ ] **Step 1: Failing tests** di `crates/server/tests/api.rs`: `info_has_urls` (`/api/info` → 200, `qr_svg` diawali `<svg`); `spa_fallback` (`GET /latihan/twinkle` → 200 `text/html`); `api_not_swallowed` (`GET /api/tidak-ada` → 404, bukan html). Uji unit `net`: `is_private` benar untuk `192.168.1.5`, `10.0.0.2`, `172.20.1.1`, salah untuk `8.8.8.8` dan `127.0.0.1`.
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement. Saat start, cetak judul, alamat utama, QR di terminal, dan lokasi folder perpustakaan. Jika port dipakai, keluar dengan pesan "Port 8080 sudah dipakai, coba --port 8081".
- [ ] **Step 4:** Run → PASS. Lalu `cargo run -p kalitune-server -- --library <tmp>`: terminal menampilkan alamat dan QR, dan `curl http://127.0.0.1:8080/api/songs` mengembalikan JSON.
- [ ] **Step 5:** Commit `server: kalitune binary with LAN address, QR and embedded web`.

### Task 8: Kerangka web + daftar lagu

**Files:**
- Create: `crates/web/Cargo.toml`, `crates/web/Trunk.toml`, `crates/web/index.html`, `crates/web/src/main.rs`, `crates/web/src/app.rs`, `crates/web/src/api.rs`, `scripts/build.ps1`, `README.md`

**Interfaces:**
- Consumes: `/api/songs`, `/api/songs/{id}`, `/api/info` (Task 6–7), tipe dari `kalitune-core`
- Produces: `api::list_songs() -> Result<Vec<SongSummary>, String>`, `api::get_song(id) -> Result<Song, String>`, `api::info() -> Result<Info, String>`.  - Rute (leptos_router): `/` daftar lagu, `/latihan/:id` halaman latihan (Task 9).

- [ ] **Step 1:** Prasyarat: `rustup target add wasm32-unknown-unknown`, `cargo install trunk --locked`.
- [ ] **Step 2:** Halaman `/`: judul "KaliTune", daftar lagu (judul, jumlah bilah, tanda "ada iringan"), ketuk → `/latihan/:id`. Saat gagal memuat, tampilkan "Tidak bisa terhubung ke laptop. Pastikan kalitune jalan dan HP di Wi-Fi yang sama." dengan tombol Coba lagi. Tema biru tua seperti versi HTML.
- [ ] **Step 3:** `scripts/build.ps1`: `trunk build --release` di `crates/web`, lalu `cargo build --release -p kalitune-server`. README: prasyarat, build, jalankan, scan QR.
- [ ] **Step 4: Verify:** jalankan build.ps1 lalu `target/release/kalitune.exe`; buka alamat LAN di browser pane dengan viewport mobile → 5 lagu tampil. Matikan server lalu muat ulang → pesan galat tampil.
- [ ] **Step 5:** Commit `web: Leptos shell and song list`.

### Task 9: Panggung latihan (canvas)

**Files:**
- Create: `crates/web/src/stage.rs`, `crates/web/src/practice.rs`, `crates/web/src/audio.rs` (bagian synth), `crates/web/src/storage.rs`

**Interfaces:**
- Consumes: `Calibration`, `Player`, `beats_for`, `layout`, `freq` (Task 2, 4, 5)
- Produces:
  - `stage::draw(ctx: &CanvasRenderingContext2d, w: f64, h: f64, song: &Song, player: &Player, cal: &Calibration, flash: &[f64], calibrating: bool)`
  - `audio::Synth { fn new() -> Option<Synth>; fn pluck(&self, pitch: u8) }` (sine ×1, ×2.76 gain 0.12, ×5.4 gain 0.05; attack 5 ms; decay eksponensial 1,8 detik)
  - `storage::load<T: DeserializeOwned>(key) -> Option<T>`, `storage::save<T: Serialize>(key, &T)`. Key: `kalitune.cal`, `kalitune.prefs`.

Tampilan mengikuti versi HTML: gradien biru, jalur bergantian, not berbentuk pil putih bercahaya dengan angka dan titik (akor berwarna krem, not yang ditunggu kuning), garis petik putih, bilah putih bentuk V berlabel angka dan titik, serta efek kilat saat dipetik. Canvas mengikuti `devicePixelRatio` dan `ResizeObserver`, dan memanggil `cal.clamp` setiap kali ukurannya berubah.

- [ ] **Step 1:** Implement loop `requestAnimationFrame`: `d = beats_for(dt, song.bpm, player.speed)` (jika tidak ada iringan) → `player.advance` → `pluck` + kilat → `draw`. Lead = `hit_y/ppb + 0.5` ketukan.
- [ ] **Step 2:** Ketuk jalur (`cal.lane_at`) → `pluck` dan kilat.
- [ ] **Step 3: Verify** di browser pane, viewport 812×375 (HP landscape): `twinkle` dimainkan, not jatuh tepat ke jalurnya, dan berbunyi saat menyentuh garis. Tangkapan layar cocok dengan versi HTML.
- [ ] **Step 4:** Commit `web: falling-note stage and synth`.

### Task 10: Kontrol latihan

**Files:**
- Modify: `crates/web/src/practice.rs`

Bilah atas (bisa disembunyikan dengan tombol "Sembunyikan"): kembali ke daftar, Main/Jeda, Ulang, Mode: jalan/tunggu, Tempo 25–150% (langkah 5), Suara, Kalibrasi, Loop, Layar penuh. Bilah progres yang bisa diklik untuk `seek`.

- Keyboard/pedal: Spasi, Enter, ArrowRight, ArrowDown, PageDown → `release()` jika menunggu, selain itu Spasi = main/jeda; `r` = ulang. Abaikan event dari input.
- Ketuk di mana saja saat `waiting` → `release()`.
- Loop: tombol "Set A" / "Set B" di posisi beat sekarang (dibulatkan ke 0,5 ketukan), "Hapus loop", dan pilihan "Tempo naik tiap putaran": mati / +5% / +10%, sampai 100%. Rentang A–B tampil sebagai pita di bilah progres.
- Setelan (mode, tempo, suara) disimpan di `kalitune.prefs`.

- [ ] **Step 1:** Implement.
- [ ] **Step 2: Verify** di browser pane: mode tunggu berhenti di not pertama dengan not kuning, lalu Spasi melanjutkan. Loop A–B dengan +10% mengulang bagian itu dan angka tempo naik 10% → 20% → … → 100%. Muat ulang halaman → mode dan tempo tetap.
- [ ] **Step 3:** Commit `web: practice controls, A-B loop and tempo ramp`.

### Task 11: Panel kalibrasi

**Files:**
- Create: `crates/web/src/calib_panel.rs`

Semua fitur versi HTML, menggunakan `Calibration`:
- Geser di panggung = pindah (`cx`, `hy`). Bulatan kuning kiri/kanan = ubah lebar sambil tepi seberang tetap.
- Tombol − + ← → ↑ ↓ (1–2 px, ditahan = berulang).
- Slider lebar bilah dan jarak not, pilihan 17/10 bilah, Balik kiri–kanan.
- Bagian "Ukuran asli (mm)": kotak kartu 85,6 × 53,98 mm × `ppm` dengan slider `ppm`, input `mm_tot` dan `mm_tine`, tombol Terapkan → `apply_mm`.
- **Baru, per bilah:** mode "Atur per bilah". Ketuk sebuah jalur untuk memilihnya (disorot), lalu ← → menggeser `tine_dx[i]`. Ada tombol "Nol-kan per bilah".
- Tombol Reset (mempertahankan `keys`), Selesai, Kecilkan.
- Setiap perubahan disimpan ke `kalitune.cal`.

- [ ] **Step 1:** Implement.
- [ ] **Step 2: Verify** di browser pane: tarik bulatan kanan → jalur paling kiri diam. Geser per bilah pada bilah ke-3 → hanya bilah itu yang pindah. Muat ulang → kalibrasi tetap. Ubah viewport 812×375 → 375×812 → 812×375 → nilainya kembali sama.
- [ ] **Step 3:** Commit `web: calibration panel with per-tine adjustment`.

### Task 12: Iringan audio + layar tetap menyala

**Files:**
- Modify: `crates/web/src/audio.rs`, `crates/web/src/practice.rs`
- Create: `crates/web/src/wake.rs`

**Interfaces:**
- Consumes: `audio_beat`, `Player::sync_to` (Task 5), `GET /api/songs/{id}/audio/{kind}` (Task 6)
- Produces: `audio::Backing { fn load(url) -> Backing; fn play(); fn pause(); fn set_rate(speed); fn seek_sec(t); fn time_sec() -> f64; fn ready() -> bool }`, `wake::keep_awake(on: bool)`

- Pilihan iringan: Asli / Tanpa vokal / Mati (hanya yang ada di `song.audio`). Setelan "Latensi" dalam ms (−300..+300) disimpan di prefs.
- Saat iringan aktif dan siap: setiap frame `player.sync_to(song, audio_beat(time_sec(), song.offset_sec, latency, song.bpm))`, `set_rate(player.speed)` dengan `preservesPitch = true`. Di mode tunggu, `pause()` saat `waiting`, lalu `play()` setelah `release()`. Seek dan loop memindahkan audio ke detik yang sesuai.
- Jika audio gagal dimuat atau belum siap → kembali ke jam internal (`beats_for`) dan tampilkan "Iringan tidak bisa diputar".
- `wake`: elemen `<video>` dengan WebM senyap 1 detik (data URI, dibuat dengan ffmpeg dan di-embed di `index.html`), `loop`, `muted`, `playsinline`. Diputar saat Main dan dihentikan saat Jeda.

- [ ] **Step 1:** Buat lagu uji: unggah MP3 pendek berisi metronom 120 bpm (buat dengan ffmpeg `sine` + `aevalsrc`) ke lagu baru dengan tab `1 1 1 1 1 1 1 1` dan bpm 120 (pakai `curl` ke API Task 6).
- [ ] **Step 2:** Implement.
- [ ] **Step 3: Verify:** di browser pane, not jatuh tepat pada bunyi klik metronom (bandingkan dengan perekaman layar atau log `time_sec` vs `beat`, selisih ≤ 50 ms). Tempo 50% → audio melambat dan not tetap sinkron. Hapus file audio di folder → muncul pesan, dan latihan tetap jalan.
- [ ] **Step 4:** Commit `web: synced backing audio and keep-awake`.

### Task 13: Uji akhir di HP

- [ ] **Step 1:** `scripts/build.ps1`, jalankan `kalitune.exe`, catat alamat dan QR.
- [ ] **Step 2:** Semua tes: `cargo test --workspace` → PASS. `cargo clippy --workspace -- -D warnings` → bersih.
- [ ] **Step 3:** Minta pemilik membuka alamat di HP lewat QR dan mencoba: daftar lagu, latihan `twinkle`, kalibrasi ke kalimbanya, dan mode tunggu. Catat masalah yang ditemukan sebagai tugas perbaikan.
- [ ] **Step 4:** Commit `docs: README run instructions` (jika ada perubahan) dan beri tag `tahap-1`.
