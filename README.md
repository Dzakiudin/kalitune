# KaliTune

[![Release](https://img.shields.io/github/v/release/Dzakiudin/kalitune?sort=semver)](https://github.com/Dzakiudin/kalitune/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-2024-orange?logo=rust)
![Platform](https://img.shields.io/badge/platform-Windows-0078D6?logo=windows)

Kalimba practice with falling notes. Put your phone behind the kalimba and play the
tine each note lands on. The `kalitune` program runs on your laptop and serves the app
to your phone over local Wi-Fi — nothing to install on the phone.

![Studio: note editor with the backing track waveform](docs/screenshots/studio-editor.png)

| Practice on the phone | Song list on the phone |
| --- | --- |
| ![Falling notes on the phone](docs/screenshots/phone-practice.png) | ![Song list](docs/screenshots/phone-list.png) |

> The app's interface is in Indonesian. Labels below are quoted as they appear on
> screen, with their meaning in brackets.

## Features

- **Falling notes on the phone**, calibrated to the tine positions of your own kalimba
  (17 or 10 keys).
- **Flow and wait modes**, tempo 25–200%, A–B loop, jump to song sections.
- **Backing audio** (original or instrumental) kept in sync with the notes, with a
  latency setting for Bluetooth speakers.
- **Studio on the laptop**: create songs from number tabs, edit notes on a timeline over
  the audio waveform, tap tempo, transpose, quantize, import/export tabs, section markers.
- **Try on phone**: one click opens the song on the phone; saving in Studio reloads it on
  the phone without losing calibration.
- A single `.exe`, no database; songs are stored as plain folders.

## Download and use (no build needed)

1. Download `kalitune-<version>-windows-x64.zip` from
   [Releases](https://github.com/Dzakiudin/kalitune/releases/latest) and extract it.
2. Run `kalitune.exe`. When Windows Firewall asks, allow it on **Private networks**.
3. Scan the QR code shown in the terminal window with your phone (phone and laptop on
   the same Wi-Fi). Open Studio on the laptop at `http://localhost:8080/studio`.

Optional: install [ffmpeg](https://ffmpeg.org/) (a build that includes the `rubberband`
filter) on your `PATH` to pitch-shift backing audio when transposing.

## Build from source

### Requirements

- Rust (stable)
- WASM target: `rustup target add wasm32-unknown-unknown`
- Trunk: `cargo install trunk --locked`

### Build

```powershell
./scripts/build.ps1
```

This builds the web UI with trunk (output in `crates/web/dist`), then the `kalitune`
server with that UI embedded.

## Run

```powershell
target/release/kalitune.exe
```

Options: `--port <port>` (default 8080) and `--library <folder>` (default
`%USERPROFILE%\Documents\KaliTune\library`).

The server is meant for a local network (Wi-Fi/LAN) only and has no authentication —
do not expose it to the internet.

## Open on the phone

Make sure the phone and laptop are on the same Wi-Fi, then scan the QR code printed in
the terminal (or type the printed address) in the phone's browser.

Extra controls on the phone's practice page:

- **Iringan** [backing]: choose **Asli** [original], **Tanpa vokal** [instrumental] or
  **Mati** [off], plus **Volume iringan** [backing volume], when the song has audio.
- **Latensi iringan** [backing latency]: open **Loop**, then move the slider
  (−300 to +300 ms) if the sound arrives late, e.g. on a Bluetooth speaker.
- **Bagian** [section]: if the song has section markers, pick one to jump there, then
  **Set A/B dari bagian** [set A/B from section] loops the current section.

## Studio (on the laptop)

Studio runs in the laptop's browser (screen at least 1024 px wide, mouse and keyboard)
for creating and editing songs, attaching backing audio, and sending songs straight to
the phone.

1. **Open Studio**: run `kalitune.exe`, then open `http://localhost:8080/studio` in the
   laptop's browser (change the port if you used `--port`).
2. **Create a song**: fill in **Lagu baru** [new song] (title, BPM 20–300, 17 or 10
   keys, and an optional number tab — left empty, it starts with one note you can
   replace in the editor), then click **Buat lagu** [create]. From the song list you can
   also **Edit**, **Ganti nama** [rename], **Hapus** [delete] or **Coba di HP** [try on
   phone].
3. **Attach backing audio**: drag an audio file (`.mp3`, `.m4a`, `.ogg`, `.wav`, up to
   50 MB) onto a song row or click **+ Audio**, then pick **Asli** [original] or
   **Tanpa vokal** [instrumental]. Tracks can also be added, replaced or removed in the
   **Iringan** section of the editor's **Alat** [tools] panel.
4. **Set tempo and offset**: in the **Alat** panel, enter the **BPM** or click
   **Ketuk tempo** [tap tempo] along with the beat (applied after a 2-second pause), then
   adjust **Offset audio** (seconds, or **−10 ms** / **+10 ms**) until the beat lines
   match the waveform.
5. **Edit notes on the timeline**: pick a **Grid** size (`1`, `1/2`, `1/4` default,
   `1/8`, `1/16` beats), click or drag the top ruler to move the playhead, then edit
   notes with the mouse and the shortcuts below.
6. **Tools** (the **Alat** panel):
   - **Transposisi** [transpose] (`−1` / `+1`): shifts every note; notes that fall out of
     range or between tines are moved an octave or to the nearest tine and get an orange
     dot (the count is shown). If the song has backing audio, the audio shift (−12..+12
     semitones) is applied on **Simpan** [save] and needs `ffmpeg` with the `rubberband`
     filter on `PATH`, or set the `KALITUNE_FFMPEG` environment variable to the `ffmpeg`
     path. Without `ffmpeg` you can still save the transposed notes with
     **Simpan tanpa menggeser iringan** [save without shifting the backing]; the backing
     keeps its old key.
   - **Kuantisasi** [quantize]: pick a grid (`1`..`1/16`, default `1/8`) and click
     **Rapikan ke grid** [snap to grid].
   - **Tab angka** [number tab]: **Ekspor tab** [export] (copy text or download `.txt`)
     and **Impor tab** [import] (**Ganti semua not** [replace all notes] or
     **Tambahkan di playhead** [insert at playhead]).
   - **Bagian** [sections]: **Tambah di playhead** [add at playhead] marks a section;
     rename it, click its beat number to jump there, or **Hapus** [delete].
7. **Save and try on the phone**: click **Simpan** (`Ctrl+S`), then **Coba di HP**
   (unsaved changes are saved first). Every connected phone opens that song; saving in
   Studio while a phone is practising the same song reloads it there without losing
   calibration.

### Studio editor shortcuts

| Action | Mouse / keyboard |
| --- | --- |
| Add a note (on the grid) | Click empty space |
| Select a note / add to selection | Click a note / `Shift+click` |
| Box-select notes | `Shift+drag` on empty space |
| Move notes | Drag the note body, or `↑` `↓` `←` `→` |
| Change note length | Drag the note's right edge |
| Cancel drag / box select | `Esc` |
| Move selected notes an octave | `Shift+↑` / `Shift+↓` |
| Select all notes | `Ctrl+A` |
| Delete selected notes | `Delete` / `Backspace` |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` (or `Ctrl+Shift+Z`) |
| Play / pause from the playhead | `Space` |
| Save | `Ctrl+S` |
| Scroll / zoom the timeline | Mouse wheel / `Ctrl+wheel` |

## If the phone can't connect

- The address is `http://...`, not `https://`. Type it exactly as printed in the terminal.
- When Windows Firewall asks about `kalitune.exe`, tick **Private networks** and allow it.
- Set the laptop's Wi-Fi network profile to **Private** (Settings > Network & internet >
  Wi-Fi > network properties).
- Phone and laptop must be on the same Wi-Fi. Guest networks or networks with
  AP/client isolation block the connection.
- If port 8080 is taken, run with `--port 8081` (or another port) and use that port in
  the address.
- If several addresses are printed, try the first one; virtual adapters (VirtualBox,
  Hyper-V, WSL) also show up in the list.

## License

MIT. See `LICENSE`.
