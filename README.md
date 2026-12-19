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

## Kalau HP tidak bisa membuka

- Alamatnya `http://...`, bukan `https://`. Ketik persis seperti yang dicetak di terminal.
- Saat Windows menampilkan peringatan Firewall untuk `kalitune.exe`, centang **Jaringan pribadi (Private)** lalu Izinkan.
- Ubah profil jaringan Wi-Fi laptop ke **Private** (Pengaturan > Jaringan & internet > Wi-Fi > properti jaringan).
- HP dan laptop harus di Wi-Fi yang sama. Wi-Fi tamu (guest) atau yang mengisolasi perangkat (AP/client isolation) memblokir koneksi.
- Kalau port 8080 sedang dipakai program lain, jalankan dengan `--port 8081` (atau port lain) dan pakai port itu di alamat.
- Kalau beberapa alamat dicetak, coba yang pertama dulu; adapter virtual (VirtualBox, Hyper-V, WSL) juga muncul di daftar.

## Lisensi

MIT. Lihat berkas `LICENSE`.
