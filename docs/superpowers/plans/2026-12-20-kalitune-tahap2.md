# KaliTune Tahap 2 (Studio) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Menambahkan Studio di browser laptop: buat/ganti nama/hapus lagu, tempel audio iringan, editor not dengan lini waktu dan gelombang audio, transposisi, kuantisasi, impor/ekspor tab, penanda bagian, dan tombol "Coba di HP". Di HP ditambah pilihan iringan Asli/Tanpa vokal/Mati, setelan latensi, dan lompat per bagian.

**Architecture:** Logika edit baru (transposisi, kuantisasi, operasi editor + undo) masuk ke `kalitune-core` sebagai fungsi murni yang diuji di native. `kalitune-server` mendapat revisi lagu (`rev`) untuk mencegah tabrakan simpan, pergeseran nada audio dengan ffmpeg, hapus audio, dan saluran kejadian SSE untuk "Coba di HP" dan "lagu berubah". `kalitune-web` mendapat rute `/studio` dan `/studio/:id` (desktop, mouse + keyboard), sedangkan halaman HP mendengarkan SSE.

**Tech Stack:** sama dengan Tahap 1 (Rust 1.100 edition 2024, axum + tokio, Leptos CSR + web-sys + gloo-net, trunk). Baru: `tokio::sync::broadcast` + `axum::response::sse`, `tokio-stream` (BroadcastStream), ffmpeg dari PATH (filter `rubberband`), `web_sys::EventSource`, `web_sys::AudioContext::decode_audio_data`.

**Spec:** `docs/superpowers/specs/2026-12-19-kalitune-design.md` (bagian "Studio (laptop)", "Latihan (HP)", "Format lagu", dan keputusan builder "Transposisi vs audio"). Konverter MP3 (Tahap 3) tidak termasuk: tidak ada kontur vokal, stem vokal, atau atur ulang hasil konversi di plan ini.

## Global Constraints

- Semua batasan Tahap 1 tetap berlaku: hanya jaringan lokal (`0.0.0.0:8080`, `--port`), penjaga Host dan Content-Type JSON, kunci C, tata letak 17/10 bilah, format tab angka, not sebagai pitch MIDI, teks antarmuka berbahasa Indonesia, tanpa service worker/Wake Lock, sinkron audio ≤ 50 ms.
- `song.json` tetap `format: 1`. Field baru ditambahkan dengan `#[serde(default)]`, jadi `song.json` Tahap 1 tetap terbaca tanpa diubah: `rev: u64`, `sections: Vec<Section>`, `AudioTrack.semitones: i8`.
- Studio dirancang untuk layar laptop (lebar ≥ 1024 px, mouse + keyboard). Halaman HP tidak boleh memuat kode atau aset Studio yang memperlambatnya secara berarti (rute terpisah dalam satu bundle wasm boleh).
- Pergeseran nada audio memakai `ffmpeg` dari PATH dengan filter `rubberband=pitch=<2^(n/12)>`, tidak merusak file asli: hasilnya disimpan sebagai file cache terpisah di folder lagu.
- Batas transposisi −12..+12 semitone. Batas upload audio tetap 50 MB. Jumlah langkah undo maksimal 200.
- Grid snap/kuantisasi yang tersedia: 1, 1/2, 1/4, 1/8, 1/16 ketukan; default editor 1/4, default kuantisasi 1/8 (spesifikasi pipeline).

## Review Focus

1. Lagu disimpan di Studio saat HP sedang melatih lagu itu → HP memuat ulang lagu tanpa error dan tanpa kehilangan kalibrasi; kalau sedang main, berhenti di posisi yang sama (Task 9).
2. Dua tab Studio menyimpan lagu yang sama → simpanan kedua ditolak 409 "Lagu sudah diubah di tempat lain. Muat ulang dulu." dan editor tidak menimpa diam-diam (Task 3, Task 7).
3. Transposisi membuat not keluar jangkauan bilah atau jatuh ke nada kromatis → not digeser ke bilah terdekat atau dipindah oktaf dan diberi penanda; jumlahnya ditampilkan; tidak ada not yang hilang diam-diam (Task 1, Task 8).
4. ffmpeg tidak ada atau gagal → lagu tetap tersimpan, `semitones` audio dikembalikan ke nilai lama, pesan jelas "Nada audio tidak bisa digeser: ffmpeg tidak ditemukan", dan audio lama tetap bisa diputar (Task 3).
5. Perubahan belum disimpan lalu pengguna menutup tab atau pindah halaman → muncul peringatan browser; tombol "Kembali" di Studio meminta konfirmasi (Task 7).

---

## File Structure

```
crates/core/src/song.rs            + Section, rev, AudioTrack.semitones
crates/core/src/transpose.rs       transpose ke bilah (snap/oktaf + penanda), quantize
crates/core/src/edit.rs            Doc editor: seleksi, operasi, undo/redo
crates/core/src/tab.rs             to_tab: batasi deret jeda (minor Tahap 1)
crates/server/src/library.rs       rev + 409, delete_audio, urutan simpan audio yang aman
crates/server/src/pitch.rs         ffmpeg rubberband ke file cache
crates/server/src/events.rs        broadcast + SSE /api/events
crates/server/src/api.rs           route baru, 413 JSON
crates/server/src/assets.rs        404 untuk file berekstensi, 405 untuk non-GET
crates/web/src/api.rs              put/post/delete + EventSource helper
crates/web/src/studio/mod.rs       rute /studio (daftar, buat, ganti nama, hapus, tempel audio)
crates/web/src/studio/timeline.rs  geometri lini waktu murni (diuji di host)
crates/web/src/studio/draw.rs      gambar canvas editor
crates/web/src/studio/editor.rs    halaman /studio/:id: interaksi, simpan
crates/web/src/studio/playback.rs  putar dari titik mana saja + iringan
crates/web/src/studio/tools.rs     transposisi, kuantisasi, tab, bagian, bpm/offset, ketuk tempo
crates/web/src/live.rs             pendengar SSE di halaman HP
crates/web/src/practice.rs         pilihan iringan, latensi, lompat bagian
```

---

### Task 1: Model lagu, transposisi, dan kuantisasi di core

**Files:**
- Modify: `crates/core/src/song.rs`, `crates/core/src/tab.rs`, `crates/core/src/lib.rs`
- Create: `crates/core/src/transpose.rs`

**Interfaces:**
- Consumes: `layout(keys) -> Option<&'static [Tine]>`, `tine_index(keys, pitch)`, `Note`, `NoteFlags { snapped, octave_moved, transcribed, edited }`.
- Produces:
  - `pub struct Section { pub beat: f64, pub name: String }` (serde).
  - `Song` field baru `#[serde(default)] pub rev: u64` dan `#[serde(default)] pub sections: Vec<Section>`; `AudioTrack` field baru `#[serde(default)] pub semitones: i8`.
  - `pub fn fit_pitch(pitch: i32, keys: u8) -> Option<(u8, bool, bool)>` → `(pitch_bilah, snapped, octave_moved)`.
  - `pub struct TransposeResult { pub notes: Vec<Note>, pub snapped: usize, pub octave_moved: usize }`
  - `pub fn transpose(notes: &[Note], semitones: i32, keys: u8) -> TransposeResult`
  - `pub fn quantize(notes: &[Note], grid: f64) -> Vec<Note>`
  - `pub const GRIDS: [f64; 5] = [1.0, 0.5, 0.25, 0.125, 0.0625];`

- [ ] **Step 1: Tulis tes yang gagal** di `transpose.rs`:
  - `old_song_json_still_loads`: JSON Tahap 1 tanpa `rev`/`sections`/`semitones` → `rev == 0`, `sections.is_empty()`, `audio[0].semitones == 0`.
  - `transpose_up_two_on_17`: not C4(60) dan E4(64) +2 → D4(62) dan F#4(66) → F#4 tidak ada di kunci C → jadi F4(65) atau G4(67) dengan `snapped == true`; aturan: pilih bilah terdekat, seri → ke bawah. Harapan: `[62, 65]`, `snapped == 1`, `octave_moved == 0`.
  - `transpose_out_of_range_moves_octave`: E6(88) +5 pada 17 bilah (maks E6) → A6 di luar → dipindah satu oktaf ke A5(81), `octave_moved == 1`. Di 10 bilah, not di bawah C4 dipindah naik satu oktaf (atau lebih sampai muat).
  - `transpose_zero_is_identity`: semitones 0 → not sama, penanda tidak berubah.
  - `transpose_never_drops_notes`: 200 not acak −12..+12 → `result.notes.len() == input.len()` dan semua `tine_index(keys, p).is_some()`.
  - `quantize_eighth`: beat 1.06 dur 0.44 grid 0.125 → beat 1.0, dur 0.5; dur hasil minimal satu grid.
  - `to_tab_caps_rests`: dua not berjarak 10 000 ketukan → string hasil `to_tab` < 2 000 karakter (jeda panjang ditulis sebagai `-:<n>`, bukan n kali `-`).
- [ ] **Step 2:** `cargo test -p kalitune-core transpose` → FAIL (modul belum ada).
- [ ] **Step 3: Implementasi.** `fit_pitch`: kalau pitch di luar jangkauan `layout(keys)`, geser per oktaf (±12) sampai masuk (`octave_moved = true`). Lalu kalau bukan nada bilah, ambil bilah terdekat (seri → yang lebih rendah, `snapped = true`). `transpose` memakai `fit_pitch`, mengatur `flags.snapped`/`flags.octave_moved` = true pada not yang berubah karena itu, `flags.edited = true` pada semua not yang digeser, dan mempertahankan urutan. `quantize` membulatkan `beat` ke grid terdekat dan `dur` ke kelipatan grid terdekat (minimal 1 grid), lalu mengurutkan. `to_tab`: deret jeda > 8 ketukan ditulis sebagai satu token `-:<n>` (parser sudah menerima `-:x`).
- [ ] **Step 4:** `cargo test -p kalitune-core` → PASS semua (tes Tahap 1 tetap lulus).
- [ ] **Step 5:** Commit `core: sections, rev, transpose and quantize`.

### Task 2: Dokumen editor dengan undo di core

**Files:**
- Create: `crates/core/src/edit.rs`
- Modify: `crates/core/src/lib.rs`

**Interfaces:**
- Consumes: `Song`, `Note`, `transpose`, `quantize`, `layout`.
- Produces:
  - `pub fn lanes(keys: u8) -> Vec<u8>` — pitch bilah urut dari rendah ke tinggi (baris editor, bawah = rendah).
  - `pub struct Doc { pub song: Song, pub sel: BTreeSet<usize>, /* undo/redo privat */ }`
  - `impl Doc`: `new(song) -> Doc`, `dirty(&self) -> bool`, `mark_saved(&mut self)`, `can_undo`, `can_redo`, `undo(&mut self) -> bool`, `redo(&mut self) -> bool`,
    `add_note(&mut self, beat: f64, pitch: u8, dur: f64) -> usize` (memilih not baru saja),
    `select(&mut self, idx: usize, additive: bool)`, `select_rect(&mut self, b0: f64, b1: f64, p0: u8, p1: u8, additive: bool)`, `select_all`, `clear_sel`,
    `delete_sel(&mut self)`, `move_sel(&mut self, d_beat: f64, d_lane: i32)`, `resize_sel(&mut self, d_dur: f64, grid: f64)`, `octave_sel(&mut self, dir: i32) -> usize` (jumlah not yang ditolak karena keluar jangkauan),
    `apply_transpose(&mut self, semitones: i32) -> TransposeResult` (juga menambah `semitones` di semua `song.audio`, dijepit −12..12),
    `apply_quantize(&mut self, grid: f64)`, `replace_notes(&mut self, notes: Vec<Note>)`,
    `set_meta(&mut self, f: impl FnOnce(&mut Song))` (judul, artis, bpm, offset, bagian — tetap masuk undo).
  - `pub const UNDO_LIMIT: usize = 200;`

- [ ] **Step 1: Tulis tes yang gagal** di `edit.rs`:
  - `lanes_17_ascending`: `lanes(17)` panjang 17, naik ketat, mulai 60, akhir 88.
  - `add_then_undo_redo`: add_note → 1 not, `dirty()`; undo → 0 not, `!dirty()`; redo → 1 not.
  - `move_by_lane_stays_on_tines`: not di lane 0 dipindah `d_lane = +2` → pitch = `lanes(17)[2]`; `d_lane` yang melewati ujung dijepit ke lane terakhir.
  - `move_keeps_beat_non_negative`: geser −5 ketukan dari beat 1 → beat 0.
  - `resize_min_one_grid`: resize −10 dengan grid 0.25 → dur 0.25.
  - `selection_survives_sort`: pilih 2 not, pindahkan melewati not lain → `sel` tetap menunjuk not yang sama (indeks diperbarui setelah urut ulang).
  - `undo_limit`: 250 operasi → `undo()` berhasil tepat 200 kali.
  - `edit_marks_flag`: not yang dipindah/diubah panjang mendapat `flags.edited = true`.
  - `octave_out_of_range_rejected`: not E6 di 17 bilah, `octave_sel(+1)` → mengembalikan 1, not tidak berubah.
  - `transpose_updates_audio_semitones`: lagu dengan 1 audio, `apply_transpose(+3)` lalu `(+12)` → `semitones == 12` (dijepit), undo kembali ke 3.
- [ ] **Step 2:** `cargo test -p kalitune-core edit` → FAIL.
- [ ] **Step 3: Implementasi.** Undo menyimpan salinan `Song` + `sel` sebelum tiap operasi (snapshot; cukup untuk lagu ribuan not), dibuang yang tertua lewat `UNDO_LIMIT`; operasi baru menghapus redo. `dirty` membandingkan dengan nomor snapshot saat `mark_saved`. Setelah tiap operasi, not diurutkan dan `sel` dipetakan ulang dengan menandai not terpilih sebelum mengurutkan.
- [ ] **Step 4:** `cargo test -p kalitune-core` → PASS.
- [ ] **Step 5:** Commit `core: editor document with undo`.

### Task 3: Server — revisi, hapus audio, geser nada, perbaikan Tahap 1

**Files:**
- Modify: `crates/server/src/library.rs`, `crates/server/src/api.rs`, `crates/server/src/assets.rs`, `crates/server/src/lib.rs`
- Create: `crates/server/src/pitch.rs`
- Test: `crates/server/tests/api.rs`

**Interfaces:**
- Consumes: `Song.rev`, `AudioTrack.semitones` (Task 1).
- Produces (HTTP):
  - `PUT /api/songs/{id}`: body `Song`. Kalau `body.rev != stored.rev` → **409** `{"error":"Lagu sudah diubah di tempat lain. Muat ulang dulu."}`. Kalau cocok, simpan dengan `rev + 1` dan balas `Song` yang tersimpan. Kalau `semitones` sebuah track berubah, buat file cache dulu (lihat `pitch.rs`); kalau gagal → **422** `{"error":"Nada audio tidak bisa digeser: <alasan>"}` dan tidak ada yang disimpan.
  - `DELETE /api/songs/{id}/audio/{kind}` → 200 `Song` (track dihapus, file asli + cache dihapus), 404 kalau tidak ada.
  - `GET /api/songs/{id}/audio/{kind}` menyajikan file cache bergeser kalau `semitones != 0`, kalau tidak file asli (tetap mendukung Range).
  - 413 berbentuk JSON `{"error":"File terlalu besar (maks 50 MB)"}`.
  - Fallback aset: path dengan ekstensi file yang tidak ada → 404; metode selain GET/HEAD → 405.
- Produces (Rust): `pub fn pitch::shifted_name(kind: AudioKind, semitones: i8) -> String` (mis. `backing.shift+3.wav`), `pub fn pitch::render(src: &Path, dst: &Path, semitones: i8) -> Result<(), PitchError>` dengan `PitchError::{NoFfmpeg, Failed(String)}`, `pub fn ffmpeg_cmd() -> std::process::Command` (bisa diganti lewat env `KALITUNE_FFMPEG` untuk tes).

- [ ] **Step 1: Tulis tes yang gagal** di `tests/api.rs`:
  - `put_with_stale_rev_conflicts`: GET lagu (rev 0) → PUT dengan rev 0 → 200 dan rev 1 → PUT lagi dengan rev 0 → 409 dengan pesan persis di atas.
  - `delete_audio_removes_track_and_file`: upload audio → DELETE → 200, `audio` kosong, file hilang dari folder; DELETE lagi → 404.
  - `pitch_shift_without_ffmpeg_is_422_and_keeps_song`: set env `KALITUNE_FFMPEG` ke path yang tidak ada, PUT dengan `semitones = 2` → 422 berisi "ffmpeg tidak ditemukan"; GET lagu → `semitones == 0`, `rev` tidak naik.
  - `pitch_shift_with_ffmpeg` (`#[ignore]` kalau ffmpeg tidak ada di PATH; dijalankan manual di Step 4): WAV 1 detik 440 Hz, `semitones = 12` → file cache ada, GET audio → 200 dan isinya berbeda dari asli.
  - `oversize_upload_is_json_413`, `missing_asset_with_extension_is_404` (`/pkg/nope.wasm`), `post_to_spa_route_is_405`.
- [ ] **Step 2:** `cargo test -p kalitune-server` → FAIL.
- [ ] **Step 3: Implementasi.** `render` menjalankan `ffmpeg -y -hide_banner -loglevel error -i <src> -af rubberband=pitch=<2^(n/12)> <dst.tmp>` lalu rename; command tidak ditemukan → `NoFfmpeg`; exit ≠ 0 → `Failed(stderr singkat)`. PUT memanggil `render` di `spawn_blocking` di luar kunci perpustakaan, lalu mengambil kunci, memeriksa `rev` lagi, dan menulis. Cache lama untuk kind itu dihapus setelah berhasil. Sekalian minor Tahap 1: `save_audio` menulis `song.json` dulu baru menghapus file lama; `list()` mencatat galat `read_dir` ke stderr.
- [ ] **Step 4:** `cargo test -p kalitune-server -- --include-ignored` → PASS (ffmpeg pemilik punya `rubberband`).
- [ ] **Step 5:** Commit `server: song revisions, audio delete and pitch shift`.

### Task 4: Server — saluran kejadian dan "Coba di HP"

**Files:**
- Create: `crates/server/src/events.rs`
- Modify: `crates/server/src/api.rs`, `crates/server/src/lib.rs`, `crates/server/Cargo.toml`
- Test: `crates/server/tests/api.rs`

**Interfaces:**
- Produces (Rust): `#[derive(Serialize, Clone)] #[serde(tag = "type", rename_all = "lowercase")] pub enum Event { Open { id: String }, Changed { id: String, rev: u64 }, Deleted { id: String } }`, `pub struct Events(broadcast::Sender<Event>)` dengan `new() -> Events` (kapasitas 64) dan `send(&self, e: Event)`. State router menjadi `AppState { lib: Arc<Library>, events: Events }` (`app_with_port` tetap jadi API publik).
- Produces (HTTP):
  - `GET /api/events` → `text/event-stream`, tiap kejadian satu `data: <json>`; keep-alive tiap 15 detik.
  - `POST /api/play` body `{"id": "..."}` (wajib `application/json`) → 204 dan kirim `Open`; id tidak ada → 404.
  - PUT lagu dan upload/hapus audio mengirim `Changed { id, rev }`; DELETE lagu mengirim `Deleted`.

- [ ] **Step 1: Tulis tes yang gagal:** `events_stream_receives_open` — buka `GET /api/events` dengan `tower::ServiceExt::oneshot`, baca body sebagai stream, lalu `POST /api/play {"id":"twinkle"}` → frame pertama berisi `"type":"open"` dan `"id":"twinkle"` dalam 2 detik. `play_unknown_id_404`. `put_emits_changed_with_rev`.
- [ ] **Step 2:** `cargo test -p kalitune-server events` → FAIL.
- [ ] **Step 3: Implementasi** dengan `axum::response::sse::{Sse, Event, KeepAlive}` dan `tokio_stream::wrappers::BroadcastStream` (pesan `Lagged` dilewati).
- [ ] **Step 4:** `cargo test -p kalitune-server` → PASS.
- [ ] **Step 5:** Commit `server: event stream and play-on-phone`.

### Task 5: Studio — daftar lagu

**Files:**
- Create: `crates/web/src/studio/mod.rs`
- Modify: `crates/web/src/api.rs`, `crates/web/src/app.rs`, `crates/web/src/main.rs`, `crates/web/style.css`

**Interfaces:**
- Consumes: API Tahap 1 + Task 3/4.
- Produces (web `api.rs`): `put_song(&Song) -> Result<Song, ApiError>` (409 → `ApiError::Status(409, msg)`), `create_song(title, tab, bpm, keys) -> Result<Song, ApiError>`, `delete_song(id)`, `upload_audio(id, kind: AudioKind, file: web_sys::File) -> Result<Song, ApiError>`, `delete_audio(id, kind)`, `play_on_phone(id)`, `audio_url(id, kind) -> String`. Rute `/studio` (komponen `StudioHome`) dan `/studio/:id` (komponen `StudioEditor`, Task 7).

- [ ] **Step 1:** Halaman `/studio`: kepala "KaliTune Studio" + alamat HP dan QR dari `/api/info` (`qr_svg` disisipkan sebagai `<img src="data:image/svg+xml;base64,...">`, bukan `inner_html`). Tabel lagu: judul, artis, bpm, bilah, ikon iringan, tombol "Edit" (→ `/studio/:id`), "Coba di HP", "Hapus" (dialog konfirmasi "Hapus lagu "<judul>"? Ini tidak bisa dibatalkan." dengan tombol "Hapus"/"Batal").
- [ ] **Step 2:** Form "Lagu baru": Judul (wajib), Tempo (bpm, default 100, 20–300), Bilah (17/10), Tab angka (textarea, boleh kosong → lagu dibuat dengan satu not C4 di ketukan 0 supaya validasi server lolos; pesan "Tab kosong: dibuat satu not awal, ganti di editor"). Galat server ditampilkan di bawah form. Berhasil → buka editor lagu itu.
- [ ] **Step 3:** Seret file audio (`.mp3 .m4a .ogg .wav`) ke baris lagu → dialog kecil "Pasang sebagai: Asli / Tanpa vokal" → upload; tampilkan progres sederhana "Mengunggah…" dan hasil. File > 50 MB ditolak di browser dengan "File terlalu besar (maks 50 MB)".
- [ ] **Step 4:** Halaman HP `/` mendapat tautan kecil "Studio (laptop)" di bawah daftar.
- [ ] **Step 5: Verifikasi:** host `cargo test --workspace`, clippy host + wasm32, `scripts/build.ps1`. Jalankan server ke folder temp, di browser 1280×800: buat lagu dari tab `1 1 5 5 6 6 5:2`, tempel WAV pendek sebagai Tanpa vokal, hapus lagu lain dengan konfirmasi; daftar di HP (`/`) ikut berubah setelah muat ulang.
- [ ] **Step 6:** Commit `web: studio song list`.

### Task 6: Editor — geometri dan gambar lini waktu

**Files:**
- Create: `crates/web/src/studio/timeline.rs` (host-compiled), `crates/web/src/studio/draw.rs`

**Interfaces:**
- Consumes: `lanes(keys)`, `digit_dots`, `Song`, `Doc.sel`.
- Produces:
  - `pub struct View { pub beat0: f64, pub px_per_beat: f64, pub lane_h: f64, pub top: f64, pub left: f64, pub lanes: usize }` dengan `x_of(beat) -> f64`, `beat_at(x) -> f64`, `lane_y(lane) -> f64`, `lane_at(y) -> Option<usize>`, `zoom_at(x, factor)` (titik di bawah kursor tetap), `visible_beats(width) -> (f64, f64)`.
  - `pub fn snap(beat: f64, grid: f64) -> f64`
  - `pub fn hit_note(notes, lanes: &[u8], view, x, y) -> Option<(usize, Hit)>` dengan `enum Hit { Body, RightEdge }` (tepi kanan = 6 px terakhir).
  - `pub fn peaks(samples: &[f32], buckets: usize) -> Vec<(f32, f32)>` (min, max per ember).
  - `pub fn draw(ctx, view, song, sel, peaks: Option<&[(f32,f32)]>, grid, playhead: f64, w, h)`.
- [ ] **Step 1: Tes host yang gagal** di `timeline.rs`: `x_beat_roundtrip`, `zoom_keeps_cursor_beat` (beat di bawah x sama sebelum/sesudah `zoom_at(x, 2.0)`), `snap_quarter` (1.13 → 1.25 dengan grid 0.25), `hit_right_edge`, `hit_none_between_lanes`, `peaks_bucket_count` dan `peaks_of_sine` (min ≈ −1, max ≈ 1), `visible_range_skips_offscreen` (render hanya not dalam rentang).
- [ ] **Step 2:** `cargo test -p kalitune-web timeline` → FAIL.
- [ ] **Step 3: Implementasi + gambar.** Kolom kiri 56 px berisi label bilah (angka + titik, warna oktaf berbeda), baris bilah selang-seling, garis ketukan (tebal tiap 4 ketukan, nomor birama di penggaris atas 24 px), garis grid tipis, gelombang audio di belakang (digeser sesuai `offset_sec`: x = beat dari `audio_beat(t, offset, 0, bpm)`), not sebagai persegi panjang bulat dengan label angka (terpilih: tepi kuning #ffd23f; penanda `snapped`/`octave_moved`: titik oranye kecil), penanda bagian di penggaris (segitiga + nama), playhead merah. Hanya not dan ember gelombang yang terlihat yang digambar. Warna mengikuti tema Tahap 1.
- [ ] **Step 4:** `cargo test --workspace` → PASS.
- [ ] **Step 5:** Commit `web: studio timeline geometry and drawing`.

### Task 7: Editor — interaksi dan simpan

**Files:**
- Create: `crates/web/src/studio/editor.rs`
- Modify: `crates/web/src/studio/mod.rs`, `crates/web/style.css`

**Interfaces:**
- Consumes: `Doc` (Task 2), `View`, `hit_note`, `snap`, `draw` (Task 6), `put_song` (Task 5).
- Produces: komponen `StudioEditor` di `/studio/:id`; `pub fn editor_key(key: &str, ctrl: bool, shift: bool) -> Option<EdKey>` di modul host-compiled `studio/keys.rs` dengan `enum EdKey { Undo, Redo, Delete, SelectAll, OctaveUp, OctaveDown, Left, Right, Up, Down, PlayPause, Save }`.

- [ ] **Step 1: Tes host yang gagal** di `studio/keys.rs`: Ctrl+Z → Undo, Ctrl+Y dan Ctrl+Shift+Z → Redo, Delete/Backspace → Delete, Ctrl+A → SelectAll, Shift+↑/↓ → OctaveUp/Down, ↑/↓ → Up/Down (pindah satu bilah), ←/→ (geser satu grid), Spasi → PlayPause, Ctrl+S → Save.
- [ ] **Step 2:** `cargo test -p kalitune-web keys` → FAIL, lalu implementasikan.
- [ ] **Step 3: Interaksi mouse** di canvas: klik ruang kosong → `add_note` di beat ter-snap, dur = grid; klik not → pilih (Shift = tambah); seret not → `move_sel` dengan snap (satu langkah undo per seretan: snapshot di awal, operasi akhir saat lepas); seret tepi kanan → `resize_sel`; seret di ruang kosong sambil tahan Shift → kotak seleksi; roda = gulir horizontal, Ctrl+roda = zoom di kursor; klik penggaris = pindah playhead. Kursor berubah di tepi kanan (`ew-resize`).
- [ ] **Step 4: Bilah atas:** Kembali, judul dan artis (bisa diedit = ganti nama lagu, lewat `set_meta`; id/folder tidak berubah), Grid (1, 1/2, 1/4, 1/8, 1/16), Urungkan, Ulangi, Simpan (aktif saat `dirty()`), Coba di HP. Simpan → `put_song`; berhasil → `mark_saved` dan pakai `rev` baru; 409 → banner "Lagu sudah diubah di tempat lain. Muat ulang dulu." dengan tombol "Muat ulang (buang perubahan)"; galat lain → banner berisi pesan server. `beforeunload` aktif saat `dirty()`; "Kembali" saat `dirty()` meminta konfirmasi "Buang perubahan yang belum disimpan?". "Coba di HP" menyimpan dulu kalau `dirty()`, baru `play_on_phone`.
- [ ] **Step 5: Verifikasi** di browser 1280×800 pada lagu `twinkle`: tambah, pindah, ubah panjang, hapus, undo/redo, Shift+↑ oktaf, simpan; buka tab kedua, simpan di tab pertama, simpan di tab kedua → banner 409. Lagu 2 000 not (buat lewat API) tetap lancar digulir.
- [ ] **Step 6:** Commit `web: studio note editor`.

### Task 8: Editor — putar, iringan, dan alat lagu

**Files:**
- Create: `crates/web/src/studio/playback.rs`, `crates/web/src/studio/tools.rs`
- Modify: `crates/web/src/studio/editor.rs`

**Interfaces:**
- Consumes: `Synth`, `Backing` (Tahap 1, `audio.rs`), `avsync::time_for_beat`, `Doc::{apply_transpose, apply_quantize, replace_notes, set_meta}`, `parse_tab`, `to_tab`.
- Produces: `pub fn tap_bpm(times_ms: &[f64]) -> Option<f64>` di modul host-compiled (rata-rata selang 4–8 ketukan terakhir, abaikan selang > 2 detik, hasil dibulatkan 0,1 dan dijepit 20–300).

- [ ] **Step 1: Tes host yang gagal:** `tap_bpm_steady_120` (ketukan tiap 500 ms → 120.0), `tap_bpm_ignores_pause` (jeda 3 detik di tengah memulai ulang hitungan), `tap_bpm_needs_two`.
- [ ] **Step 2: Putar** (Spasi/tombol Putar): mulai dari playhead, synth memetik not yang dilewati playhead, iringan pilihan (Asli / Tanpa vokal / Mati) diputar dari `time_for_beat(playhead, offset, 0, bpm)` dan menjadi jam saat siap (seperti Latihan). Playhead bergerak dan layar ikut bergulir saat playhead keluar 80% lebar. Gelombang dibuat dari track yang dipilih dengan `decode_audio_data` + `peaks` (sekali per track; file > 50 MB tidak mungkin karena batas upload).
- [ ] **Step 3: Panel alat** (kanan, bisa dilipat):
  - Tempo: angka bpm + "Ketuk tempo" (tap_bpm) — lewat `set_meta`.
  - Offset audio: angka detik (langkah 0,01) + tombol −10 ms/+10 ms; gelombang dan grid langsung bergeser sehingga ketukan bisa diselaraskan dengan mata.
  - Transposisi: −1/+1 semitone dan angka total; hasil `apply_transpose` ditampilkan "<n> not digeser ke bilah terdekat, <m> not dipindah oktaf"; catatan "Nada iringan ikut digeser saat disimpan (butuh ffmpeg)".
  - Kuantisasi: pilih grid (default 1/8) + "Rapikan ke grid" (`apply_quantize`, satu langkah undo).
  - Tab angka: "Ekspor tab" (textarea hanya-baca + "Salin" + "Unduh .txt"; ambil peringatan jumlah not di luar bilah dari `to_tab`), "Impor tab" (textarea + "Ganti semua not" / "Tambahkan di playhead"; jumlah not yang dilewati ditampilkan).
  - Bagian: daftar penanda (nama + ketukan), "Tambah di playhead" (nama default "Bagian <n>"), ganti nama, hapus — lewat `set_meta`.
  - Iringan: daftar track (Asli / Tanpa vokal) dengan "Hapus" (`delete_audio`, konfirmasi) dan "Ganti file".
- [ ] **Step 4: Verifikasi** di browser: tempel WAV klik 120 bpm ke lagu baru, atur bpm lewat Ketuk tempo, geser offset sampai garis ketukan tepat di puncak klik, putar dari tengah lagu (selisih audio ≤ 50 ms di readout debug yang sama dengan Latihan), transposisi +2 lalu simpan → audio di GET terdengar lebih tinggi (cek panjang file cache/nama), ekspor tab lalu impor lagi menghasilkan not yang sama.
- [ ] **Step 5:** Commit `web: studio playback and song tools`.

### Task 9: HP — "Coba di HP" dan muat ulang otomatis

**Files:**
- Create: `crates/web/src/live.rs`
- Modify: `crates/web/src/app.rs`, `crates/web/src/practice.rs`

**Interfaces:**
- Consumes: `/api/events` (Task 4).
- Produces: `pub fn parse_event(data: &str) -> Option<LiveEvent>` (host-compiled) dengan `enum LiveEvent { Open(String), Changed(String, u64), Deleted(String) }`; komponen `LiveListener` dipasang sekali di `App` untuk rute non-Studio.

- [ ] **Step 1: Tes host yang gagal:** `parse_open`, `parse_changed_rev`, `parse_garbage_is_none`.
- [ ] **Step 2: Implementasi.** `EventSource("/api/events")` dibuat sekali, ditutup saat aplikasi dibuang; `EventSource` menyambung ulang sendiri. `Open(id)` → navigasi ke `/latihan/<id>` (kalau sudah di lagu itu, muat ulang lagunya). `Changed(id, rev)` saat sedang di `/latihan/<id>` → ambil ulang lagu; kalau `rev` lebih baru, ganti lagu di runtime tanpa memuat ulang halaman: kalibrasi tidak tersentuh, posisi ketukan dipertahankan (dijepit ke panjang baru), status main/jeda tetap, iringan dimuat ulang. `Changed` di `/` → daftar diambil ulang. `Deleted(id)` saat melatih lagu itu → kembali ke `/` dengan pesan "Lagu ini dihapus di laptop." Rute `/studio*` tidak memasang pendengar.
- [ ] **Step 3: Verifikasi:** dua jendela browser (Studio 1280×800, HP 812×375 di alamat LAN): "Coba di HP" membuka lagu di jendela HP; edit + simpan saat HP sedang main → not berubah di HP dalam ~1 detik tanpa reset kalibrasi; hapus lagu → HP kembali ke daftar.
- [ ] **Step 4:** Commit `web: live open and reload from studio`.

### Task 10: HP — pilihan iringan, latensi, lompat bagian

**Files:**
- Modify: `crates/web/src/practice.rs`, `crates/web/src/controls.rs`, `crates/web/src/avsync.rs`

**Interfaces:**
- Consumes: `Song.sections`, `AudioKind`, `Prefs` (Tahap 1).
- Produces: `Prefs` field baru `#[serde(default)] track: TrackPref` (`enum TrackPref { Original, Backing, Off }`, default Backing) dan `#[serde(default)] latency_ms: i32` (dijepit −300..300); `pub fn pick_track(tracks: &[AudioTrack], pref: TrackPref) -> Option<AudioKind>` menggantikan versi lama (pilihan tidak ada → jatuh ke track lain yang ada; `Off` → None); `pub fn section_at(sections: &[Section], beat: f64) -> Option<usize>`.

- [ ] **Step 1: Tes host yang gagal:** `pick_track_prefers_choice`, `pick_track_falls_back`, `pick_track_off`, `old_prefs_json_loads` (JSON Tahap 1 → `track == Backing`, `latency_ms == 0`), `latency_clamped`, `section_at_boundaries`.
- [ ] **Step 2: Implementasi UI.** Saklar "Iringan" diganti pilihan "Iringan: Asli / Tanpa vokal / Mati" (hanya track yang ada yang bisa dipilih). Di panel Loop ditambah "Latensi iringan" −300..+300 ms langkah 10 dengan keterangan "Naikkan kalau suara terdengar terlambat (speaker Bluetooth)"; nilai dipakai sebagai `latency_sec` di `audio_beat`/`time_for_beat`. Kalau lagu punya bagian: pilihan "Bagian" di bilah atas berisi nama-nama bagian; memilih → seek ke ketukan bagian (seperti klik progress bar), dan tombol "Set A/B dari bagian" mengisi loop A–B dengan awal bagian itu sampai awal bagian berikutnya (atau akhir lagu). Nama bagian aktif tampil di bilah. Sekalian minor Tahap 1: `Rt::resize` memanggil `clamp_cx` dan menaikkan `cal_tick` setelah menjepit kalibrasi.
- [ ] **Step 3: Verifikasi** di browser 812×375: lagu dengan dua track dan tiga bagian; ganti iringan saat main (audio berganti di posisi yang sama); latensi +100 ms menggeser drift readout ±100 ms; pilih bagian 2 lalu "Set A/B dari bagian" → loop berputar di bagian itu.
- [ ] **Step 4:** Commit `web: track choice, latency and section jumps`.

### Task 11: Uji akhir, README, tag

**Files:**
- Modify: `README.md`

- [ ] **Step 1:** `scripts/build.ps1` → sukses (termasuk clippy wasm32). `cargo test --workspace -- --include-ignored` → PASS. `cargo clippy --workspace --all-targets -- -D warnings` → bersih.
- [ ] **Step 2:** README ditambah bagian "Studio (di laptop)": buka `http://localhost:8080/studio`, buat lagu dari tab, tempel iringan, atur bpm/offset, edit not, Simpan, Coba di HP; catatan bahwa geser nada iringan butuh ffmpeg dengan rubberband di PATH.
- [ ] **Step 3:** Minta pemilik mencoba alur lengkap: buat lagu di Studio dari tab miliknya, tempel MP3, selaraskan offset, edit beberapa not, "Coba di HP", latihan dengan iringan Tanpa vokal dan loop per bagian. Catat masalah sebagai tugas perbaikan.
- [ ] **Step 4:** Commit `docs: studio usage`, tag `tahap-2`, push ke `origin` (main + tag).
