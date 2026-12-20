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

Server ini dibuat khusus untuk jaringan lokal (Wi-Fi/LAN) tanpa autentikasi — jangan
diekspos ke internet.

## Buka di HP

Pastikan HP dan laptop ada di Wi-Fi yang sama, lalu scan kode QR yang tampil di
terminal (atau ketik alamat yang dicetak) di browser HP.

Di halaman latihan HP tersedia kontrol tambahan:

- **Iringan**: pilih **Asli**, **Tanpa vokal**, atau **Mati** (serta **Volume iringan**)
  jika lagu memiliki file audio.
- **Latensi iringan**: buka tombol **Loop**, lalu atur penggeser **Latensi iringan**
  (−300 sampai +300 ms) bila suara terdengar terlambat, misalnya saat memakai speaker
  Bluetooth.
- **Bagian**: bila lagu memiliki penanda bagian, pilih dari daftar **Bagian** untuk
  melompat ke sana, lalu klik **Set A/B dari bagian** untuk mengulang bagian yang
  sedang aktif.

## Studio (di laptop)

Studio dipakai di browser laptop (lebar layar minimal 1024 px, mouse + keyboard) untuk
membuat dan mengedit lagu, memasang audio iringan, dan mengirimnya langsung ke HP.

1. **Buka Studio**: jalankan `kalitune.exe`, lalu buka `http://localhost:8080/studio`
   di browser laptop (sesuaikan port bila memakai `--port`).
2. **Buat lagu baru**: isi formulir **Lagu baru** (judul, BPM 20–300, 17 atau 10 bilah,
   dan tab angka opsional — bila tab dikosongkan dibuat satu not awal yang bisa diganti
   di editor) lalu klik **Buat lagu**. Dari daftar lagu Anda juga bisa memilih **Edit**,
   **Ganti nama**, **Hapus**, atau **Coba di HP**.
3. **Pasang audio iringan**: seret file audio (`.mp3`, `.m4a`, `.ogg`, `.wav`, maks
   50 MB) ke baris lagu di daftar atau klik **+ Audio**, lalu pilih **Asli** atau
   **Tanpa vokal**. File iringan juga bisa dipasang, diganti, atau dihapus dari bagian
   **Iringan** di panel **Alat** dalam editor.
4. **Atur tempo dan offset**: di panel **Alat** kanan, isi **BPM** atau klik
   **Ketuk tempo** mengikuti ketukan lagu (diterapkan otomatis setelah jeda 2 detik),
   lalu geser **Offset audio** (detik atau tombol **−10 ms** / **+10 ms**) hingga garis
   ketukan sejajar dengan gelombang audio.
5. **Edit not di lini waktu**: pilih ukuran **Grid** (`1`, `1/2`, `1/4` bawaan, `1/8`,
   `1/16` ketukan), klik atau seret penggaris atas untuk memindahkan playhead, lalu edit
   not dengan mouse dan pintasan di tabel bawah.
6. **Gunakan alat bantu** (panel **Alat**):
   - **Transposisi (`−1` / `+1`)**: menggeser semua not; not yang keluar jangkauan atau
     jatuh di antara bilah otomatis dipindah oktaf atau digeser ke bilah terdekat dan
     diberi penanda titik oranye (jumlahnya ditampilkan). Bila lagu memiliki iringan,
     rentang geser nada audio −12..+12 semitone dan diterapkan saat **Simpan** —
     membutuhkan `ffmpeg` dengan filter `rubberband` di `PATH`, atau atur variabel
     lingkungan `KALITUNE_FFMPEG` ke path `ffmpeg`. Tanpa `ffmpeg`, Anda tetap bisa
     menyimpan not yang ditransposisi lewat tombol **Simpan tanpa menggeser iringan**
     (iringan tetap di nada lama).
   - **Kuantisasi**: pilih grid (`1`..`1/16`, bawaan `1/8`) lalu klik **Rapikan ke grid**.
   - **Tab angka**: **Ekspor tab** (salin teks atau unduh `.txt`) dan **Impor tab**
     (**Ganti semua not** atau **Tambahkan di playhead**).
   - **Bagian**: klik **Tambah di playhead** untuk menandai bagian lagu, ubah namanya,
     klik angka ketukan untuk melompat, atau **Hapus**.
7. **Simpan dan coba di HP**: klik **Simpan** (`Ctrl+S`), lalu klik **Coba di HP**
   (bila masih ada perubahan di editor, lagu disimpan dulu otomatis). Browser HP yang
   sedang terhubung akan langsung membuka lagu itu; menyimpan perubahan di Studio saat
   HP sedang melatih lagu yang sama otomatis memuat ulang lagu di HP tanpa menghilangkan
   kalibrasi.

### Pintasan editor Studio

| Aksi | Mouse / Keyboard |
| --- | --- |
| Tambah not (sesuai grid) | Klik ruang kosong |
| Pilih not / tambah pilihan | Klik not / `Shift+klik` |
| Pilih beberapa not (kotak) | `Shift+seret` di ruang kosong |
| Pindah not | Seret badan not, atau `↑` `↓` `←` `→` |
| Ubah panjang not | Seret tepi kanan not |
| Batal seret / kotak pilih | `Esc` |
| Pindah oktaf not terpilih | `Shift+↑` / `Shift+↓` |
| Pilih semua not | `Ctrl+A` |
| Hapus not terpilih | `Delete` / `Backspace` |
| Urungkan / Ulangi | `Ctrl+Z` / `Ctrl+Y` (atau `Ctrl+Shift+Z`) |
| Putar / Jeda dari playhead | `Spasi` |
| Simpan | `Ctrl+S` |
| Gulir / Zoom lini waktu | Roda mouse / `Ctrl+roda` |

## Kalau HP tidak bisa membuka

- Alamatnya `http://...`, bukan `https://`. Ketik persis seperti yang dicetak di terminal.
- Saat Windows menampilkan peringatan Firewall untuk `kalitune.exe`, centang **Jaringan pribadi (Private)** lalu Izinkan.
- Ubah profil jaringan Wi-Fi laptop ke **Private** (Pengaturan > Jaringan & internet > Wi-Fi > properti jaringan).
- HP dan laptop harus di Wi-Fi yang sama. Wi-Fi tamu (guest) atau yang mengisolasi perangkat (AP/client isolation) memblokir koneksi.
- Kalau port 8080 sedang dipakai program lain, jalankan dengan `--port 8081` (atau port lain) dan pakai port itu di alamat.
- Kalau beberapa alamat dicetak, coba yang pertama dulu; adapter virtual (VirtualBox, Hyper-V, WSL) juga muncul di daftar.

## Lisensi

MIT. Lihat berkas `LICENSE`.
