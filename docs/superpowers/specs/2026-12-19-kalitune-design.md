# KaliTune — desain

Tanggal: 2026-12-19
Status: draf, menunggu persetujuan

## Maksud dan alasannya

KaliTune adalah alat bantu latihan kalimba. Not jatuh ke bilah di layar HP, dan HP ditaruh di belakang kalimba asli supaya jalur not di layar tepat di belakang bilah sungguhan. Konsepnya seperti aplikasi kalimba di TikTok @myspringlullaby, atau seperti Synthesia untuk kalimba.

Versi pertama sudah ada sebagai satu file HTML (`D:\#My Project\Video animasi\kalimba-web\index.html`). Isinya: not jatuh, 17/10 bilah, kalibrasi layar ke ukuran asli (geser/tarik dan ukuran mm dengan takaran kartu ATM), mode tunggu, tempo, dan editor tab angka. KaliTune menulis ulang semua itu dari nol pakai Rust dan menambahkan fitur yang lebih lengkap.

Alasan utamanya: pemilik ingin bisa latihan **lagu apa saja dari MP3 miliknya sendiri**, terutama lagu pop yang ada vokalnya (contoh dari akun tadi: Kahitna, yung kai, Andmesh), tanpa harus menulis tab dengan tangan. Pemilik memutuskan menulisnya ulang dalam Rust.

## Keputusan pemilik

- Bahasa: **Rust**.
- Fitur utama "musik sendiri" = **MP3 diubah otomatis jadi not kalimba**.
- Konversi berjalan **di laptop**. Latihan dilakukan **di HP**.
- Susunan: **satu program di laptop yang melayani dua layar**. Browser laptop dipakai untuk impor, konversi, dan edit. HP di Wi-Fi yang sama membuka alamat laptop untuk latihan.

## Urutan pengerjaan (keputusan pemilik)

Konverter MP3 dikerjakan **paling akhir**. Semua bagian lain dibangun dulu:

- **Tahap 1:** workspace, `kalitune-core` (model lagu, tab angka, tata letak bilah), server lokal dengan alamat dan QR, perpustakaan lagu, dan pemutar Latihan di HP (setara versi HTML plus fitur baru).
- **Tahap 2:** Studio di laptop: editor not, impor/ekspor tab, impor audio sebagai iringan (tanpa konversi; offset dan bpm diatur manual), dan "Coba di HP".
- **Tahap 3:** konverter MP3 ke not (`kalitune-transcribe`). Tiga hal ini baru diputuskan saat tahap ini dimulai: melodi saja atau dengan iringan, 5 lagu uji, dan model pembaca nada.

Selama tahap 1–2, lagu dibuat dari tab angka atau editor. Audio iringan bisa ditempel ke lagu dan diatur bpm/offset-nya dengan tangan.

## Keputusan builder setelah review (bisa dikoreksi pemilik)

- **Offline:** versi ini latihan butuh laptop menyala di Wi-Fi yang sama. Alasannya: service worker dan Wake Lock mewajibkan HTTPS, sedangkan alamat LAN `http://192.168.x.x` tidak memenuhi syarat itu. HP tetap menyimpan setelan kalibrasi dan lagu terakhir di IndexedDB (jalan di HTTP), tapi tidak ada mode offline penuh. Layar dijaga tetap menyala dengan trik video senyap yang jalan di HTTP. Mode offline penuh dengan HTTPS jadi kandidat versi berikutnya. Goal 6 ditunda.
- **Transposisi vs audio:** kalau not digeser kuncinya, audio iringan ikut digeser nadanya di laptop (ffmpeg rubberband) saat disimpan.
- **Tempo saat latihan:** audio diputar dengan `playbackRate` dan nada tetap (`preservesPitch`). Not mengikuti `currentTime` audio. Di mode tunggu, audio berhenti di tiap not dan lanjut saat diketuk.

## Tujuan

1. Impor MP3 di laptop, lalu dalam beberapa menit jadi lagu kalimba 17 bilah yang bisa dimainkan.
2. Editor not di laptop yang nyaman untuk membetulkan hasil konversi. Ini wajib, karena konversi otomatis tidak akan 100% benar.
3. Lagu yang disimpan di laptop langsung muncul di HP untuk latihan.
4. Pemutar latihan di HP minimal setara versi HTML: not jatuh, kalibrasi ke ukuran fisik, mode jalan/tunggu, dan tempo.
5. Saat latihan, lagu asli atau iringannya (tanpa vokal) bisa diputar, sinkron dengan not.
6. HP tetap bisa latihan lagu yang sudah tersinkron walaupun laptop mati atau beda jaringan.

## Bukan tujuan (versi ini)

- Aplikasi Android/iOS native atau rilis di Play Store.
- Konversi MP3 di HP.
- Akun, login, cloud, atau berbagi lagu ke orang lain.
- Mendeteksi petikan kalimba asli lewat mikrofon HP. Ini kandidat versi berikutnya, karena mikrofon di browser HP butuh HTTPS.
- Impor MIDI. Ini kandidat versi berikutnya; format lagu disiapkan supaya bisa menampungnya.
- Kalimba kromatis atau kunci selain C. Tetap 17 bilah dan 10 bilah kunci C seperti versi HTML.

## Anti-tujuan (gagal walaupun "jalan")

- Hasil konversi begitu berantakan sampai lebih cepat menulis tab dari nol. Melodi utama yang dikenali harus jelas dan sebagian besar not di tempat yang benar.
- Not di layar tidak pas dengan bilah asli, atau kalibrasinya hilang sendiri.
- Not jatuh tidak sinkron dengan audio iringan (meleset terasa > ~50 ms).
- Pemasangan rumit: lebih dari "jalankan satu program, buka alamat di HP".
- Program terbuka ke internet. Hanya untuk jaringan lokal.

## Batasan

- Laptop pemilik: Windows 11, GPU NVIDIA, Rust 1.100 terpasang, ffmpeg terpasang.
- HP: diasumsikan Android dengan Chrome (belum dipastikan). Pemutar harus jalan juga di Safari iOS kalau tidak terlalu mahal.
- Lagu adalah MP3 milik pemilik untuk latihan pribadi. File audio tidak disebarkan ke mana pun selain laptop dan HP pemilik.
- Model AI (pemisah vokal, pembaca nada) diunduh saat pertama kali dipakai, tidak dimasukkan ke repo. Lisensinya harus mengizinkan pemakaian ini (Demucs MIT, RMVPE MIT, basic-pitch Apache-2.0).

## Pendekatan yang dipertimbangkan

| Pendekatan | Isinya | Untung | Rugi |
|---|---|---|---|
| A. Dua program | Konverter di laptop menghasilkan file `.kalitune`, lalu dikirim lewat WA/Drive ke aplikasi web di HP | HP tidak perlu terhubung ke laptop | Editor di layar HP sempit; bolak-balik kirim file setiap edit |
| B. App desktop + app HP | Aplikasi jendela di laptop dan aplikasi web terpisah di HP | Editor nyaman | Tampilan dibuat dua kali; sinkronisasi tetap harus diurus |
| **C. Satu program, dua layar** (dipilih) | `kalitune` di laptop menjadi server lokal; laptop dan HP membuka tampilan web yang sama | Satu kode tampilan; edit di laptop langsung bisa dicoba di HP | Sinkron butuh Wi-Fi yang sama (diatasi dengan simpanan offline di HP) |

Pemilik memilih C.

Untuk konversi, yang dipertimbangkan: (1) membaca nada langsung dari MP3 campuran, yang buruk untuk lagu pop karena iringan mengacaukan; (2) model polifonik langsung pada campuran, hasilnya terlalu ramai; (3) **pisahkan vokal dulu, lalu baca nada vokalnya** (dipilih). Pilihan 3 paling cocok karena melodi kalimba cover biasanya mengikuti vokal.

## Bentuk sistem

Satu workspace Cargo:

- `kalitune-core`: model lagu, parser tab angka, tata letak bilah (17/10), transposisi dan penyesuaian ke bilah, kuantisasi ritme. Dikompilasi untuk native dan wasm, dipakai bersama server dan tampilan.
- `kalitune-transcribe`: pipeline MP3 ke not (lihat di bawah). Native saja.
- `kalitune-server`: biner `kalitune`. Menjalankan server HTTP, menyajikan tampilan web, API perpustakaan lagu, dan antrean konversi dengan laporan progres.
- `kalitune-web`: tampilan web dalam Rust yang dikompilasi ke WebAssembly. Berisi dua bagian: **Studio** (laptop: impor, konversi, editor) dan **Latihan** (HP: pemutar). PWA supaya bisa dipasang di layar utama HP dan jalan offline.

Saat dijalankan, `kalitune` menampilkan alamat jaringan lokal dan **kode QR** (di terminal dan di halaman Studio) supaya HP tinggal scan.

### Pipeline konversi MP3 ke not

1. Decode MP3/M4A/WAV dan resample.
2. **Pisahkan vokal dan iringan** dengan Demucs (htdemucs) via ONNX Runtime. Pakai GPU NVIDIA kalau tersedia, CPU kalau tidak. Target: lagu 4 menit selesai < 2 menit di laptop pemilik.
3. **Baca nada vokal** dari hasil vokal (default RMVPE; builder boleh membandingkan dengan basic-pitch dan memilih yang hasilnya lebih baik pada 3–5 lagu uji).
4. **Potong jadi not**: kontur nada dibagi jadi not dengan awal, panjang, dan nada; vibrato dan getaran kecil dibuang.
5. **Deteksi tempo dan ketukan**, lalu kuantisasi not ke grid (default 1/8 ketukan, bisa diubah).
6. **Deteksi kunci lagu**, lalu transposisi supaya melodi muat di bilah kalimba (C4–E6 untuk 17 bilah). Not kromatis yang tidak ada di kalimba digeser ke not terdekat dan ditandai. Frasa yang keluar jangkauan dipindah satu oktaf dan ditandai.
7. Simpan hasilnya sebagai lagu, beserta audio asli dan iringan (stem tanpa vokal), plus kontur nada vokal untuk ditampilkan di editor.

Setiap tahap melaporkan progres ke Studio. Pengguna bisa mengatur ulang tahap 5–6 (grid, transposisi) tanpa mengulang tahap 2–3 yang berat.

### Format lagu

Satu folder per lagu di perpustakaan laptop: `song.json` + file audio (asli dan iringan). `song.json` memuat judul, artis, bpm dan peta ketukan, offset audio, jumlah bilah, dan daftar not (waktu dalam ketukan, panjang, nada sebagai pitch MIDI, plus penanda "digeser/dipindah oktaf/dari konversi/diedit"). Not disimpan sebagai pitch, bukan nomor bilah, supaya nanti bisa dipakai untuk MIDI dan kalimba lain. Ada nomor versi format.

Tab angka (format versi HTML: `1 1 5 5 6 6 5:2`, `1°`, `(1 3 5)`) tetap bisa diimpor dan diekspor.

### Studio (laptop)

- Daftar lagu: impor MP3 (seret file), progres konversi, ganti nama, hapus.
- Editor not: lini waktu dengan 17 jalur, gelombang audio, dan kontur nada vokal di belakangnya. Tambah, hapus, geser, dan ubah panjang not; snap ke grid; pilih banyak not sekaligus; geser oktaf. Undo/redo. Putar dari titik mana saja dengan audio asli/iringan/vokal saja, plus suara kalimba sintetis.
- Atur ulang transposisi dan grid kuantisasi.
- Impor/ekspor tab angka.
- Tombol "Coba di HP": lagu yang terbuka langsung tampil di HP yang sedang terhubung.

### Latihan (HP)

- Semua fitur versi HTML: not jatuh berlabel angka bertitik, 17/10 bilah, kalibrasi geser/tarik dan ukuran mm dengan kartu, garis petik, lebar bilah, balik kiri–kanan, mode jalan/tunggu, tempo, layar penuh, dan pedal bluetooth/spasi.
- **Baru:** setelan posisi per bilah, untuk kalimba yang jarak bilahnya tidak rata.
- **Baru:** iringan audio (asli / tanpa vokal / mati), sinkron dengan not memakai jam audio, plus setelan offset latensi.
- **Baru:** loop bagian A–B, tempo naik bertahap setiap putaran, dan lompat per bagian.
- Setelan kalibrasi disimpan per HP. Mode offline penuh ditunda (lihat keputusan builder).
- Layar tetap menyala selama latihan (trik video senyap, karena Wake Lock butuh HTTPS).

## Yang diserahkan ke builder

- Framework tampilan web Rust (misalnya Leptos atau Dioxus) dan cara menggambar not jatuh (canvas 2D atau WebGL), selama lancar 60 fps di HP kelas menengah.
- Framework server (misalnya axum), crate audio, dan cara menjalankan ONNX (misalnya `ort`).
- Model pembaca nada (RMVPE atau basic-pitch), berdasarkan uji dengan beberapa lagu.
- Cara sinkron HP dan laptop (polling atau websocket) dan cara simpan offline (service worker + IndexedDB).
- Detail algoritma potong not, deteksi tempo, dan deteksi kunci.
- Lokasi folder perpustakaan di laptop (default di folder dokumen pengguna) dan port (default 8080).

## Kriteria sukses

- Pada 5 lagu pop uji pilihan pemilik, melodi vokalnya dikenali dan bisa diikuti setelah diedit < 10 menit per lagu.
- Dari laptop mati sampai latihan di HP: jalankan `kalitune`, scan QR, pilih lagu. Tidak ada langkah lain.
- Kalibrasi yang sudah pas tetap pas setelah HP dibuka lagi.
