# KaliTune

Latihan kalimba dengan not jatuh. Program `kalitune` jalan di laptop dan menyajikan
aplikasinya ke HP lewat Wi-Fi lokal.

## Prasyarat

- Rust (stable)
- Target WASM: `rustup target add wasm32-unknown-unknown`
- Trunk: `cargo install trunk --locked`

## Build

```powershell
./scripts/build.ps1
```

Skrip ini membangun web UI dengan trunk (hasil di `crates/web/dist`), lalu server
`kalitune` dengan UI tersebut tertanam.

## Jalankan

```powershell
target/release/kalitune.exe
```

Opsi: `--port <port>` (bawaan 8080) dan `--library <folder>` (bawaan
`%USERPROFILE%\Documents\KaliTune\library`).

## Buka di HP

Pastikan HP dan laptop ada di Wi-Fi yang sama, lalu scan kode QR yang tampil di
terminal (atau ketik alamat yang dicetak) di browser HP.
