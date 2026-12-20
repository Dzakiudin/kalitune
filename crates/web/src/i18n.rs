//! Internasionalisasi (Bahasa Inggris & Bahasa Indonesia) — murni dan diuji di host.

use kalitune_core::{AudioKind, SongError};

/// Kunci `localStorage` untuk pilihan bahasa pengguna (`"en"` atau `"id"`).
pub const KEY_LANG: &str = "kalitune.lang";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Id,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Id => "id",
        }
    }

    pub fn from_code(s: &str) -> Option<Lang> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("en") {
            Some(Lang::En)
        } else if s.eq_ignore_ascii_case("id") {
            Some(Lang::Id)
        } else {
            None
        }
    }

    /// Ambil teks statis untuk varian `Str`; kompilator menjamin kedua bahasa lengkap.
    pub fn t(self, msg: Str) -> &'static str {
        match self {
            Lang::En => match msg {
                // Umum / navigasi
                Str::Back => "Back",
                Str::BackArrow => "← Back",
                Str::Cancel => "Cancel",
                Str::Save => "Save",
                Str::Saving => "Saving…",
                Str::Delete => "Delete",
                Str::Deleting => "Deleting…",
                Str::Done => "Done",
                Str::Reset => "Reset",
                Str::TryAgain => "Try again",
                Str::DismissMessage => "Dismiss message",
                Str::PageNotFound => "Page not found.",
                Str::LoadingSongs => "Loading songs…",
                Str::LoadingSong => "Loading song…",
                Str::NoSongsYet => "No songs yet.",
                Str::HasBackingTag => "has backing",
                Str::StudioLaptopLink => "Studio (laptop)",
                Str::DeletedOnLaptop => "This song was deleted on the laptop.",

                // Latihan (HP)
                Str::Play => "Play",
                Str::Pause => "Pause",
                Str::Restart => "Restart",
                Str::ModeWait => "Mode: wait",
                Str::ModeRun => "Mode: run",
                Str::Tempo => "Tempo",
                Str::SoundOn => "Sound: on",
                Str::SoundOff => "Sound: off",
                Str::Backing => "Backing",
                Str::Original => "Original",
                Str::Instrumental => "Instrumental",
                Str::Off => "Off",
                Str::BackingVolume => "Backing volume",
                Str::Section => "Section",
                Str::SetAbFromSection => "Set A/B from section",
                Str::Calibrate => "Calibrate",
                Str::Loop => "Loop",
                Str::ExitFullScreen => "Exit full screen",
                Str::FullScreen => "Full screen",
                Str::Hide => "Hide",
                Str::Show => "Show",
                Str::SetA => "Set A",
                Str::SetB => "Set B",
                Str::ClearLoop => "Clear loop",
                Str::SpeedUpEachLoop => "Speed up each loop",
                Str::BackingLatency => "Backing latency",
                Str::LatencyHint => "Increase if audio sounds late (Bluetooth speaker)",
                Str::WaitPrompt => "Pluck yellow note, then tap screen / space",
                Str::AudioLoadFailed => "Failed to load backing track",
                Str::AudioBlockedTap => "Couldn't play backing track — tap Play again",
                Str::AudioBlockedClick => "Couldn't play backing track — click Play again",

                // Panel kalibrasi
                Str::CalCardLine1 => "Place a bank/ID card here",
                Str::CalCardLine2 => "and match its size",
                Str::CalExpand => "Expand",
                Str::CalMinimize => "Minimize",
                Str::CalIntro => {
                    "Place your phone behind the kalimba. Drag on screen to move the lanes. Drag the left/right yellow handles until each lane aligns behind its tine. White line = tine tips where you pluck."
                }
                Str::CalKeyCount => "Key count",
                Str::CalTotalWidth => "Total width",
                Str::CalAriaWidthDec => "Decrease total width",
                Str::CalAriaWidthInc => "Increase total width",
                Str::CalShift => "Shift",
                Str::CalAriaShiftLeft => "Shift left",
                Str::CalAriaShiftRight => "Shift right",
                Str::CalPluckLine => "Pluck line",
                Str::CalAriaLineUp => "Move pluck line up",
                Str::CalAriaLineDown => "Move pluck line down",
                Str::CalKeyWidth => "Key width",
                Str::CalNoteSpacing => "Note spacing",
                Str::CalOrder => "Order",
                Str::CalFlip => "Flip left–right",
                Str::CalPerKey => "Per key",
                Str::CalAdjustPerKey => "Adjust per key",
                Str::CalZeroPerKey => "Zero per key",
                Str::CalTapLane => "Tap a lane on screen",
                Str::CalAriaTineLeft => "Shift selected key left",
                Str::CalAriaTineRight => "Shift selected key right",
                Str::CalRealSize => "Real size (mm)",
                Str::CalStep1 => {
                    "1. Place a bank/ID card over the yellow box and drag the slider until it matches exactly."
                }
                Str::CalScreenScale => "Screen scale",
                Str::CalStep2 => "2. Measure your kalimba with a ruler.",
                Str::CalLeftToRight => "Left → right edge",
                Str::CalSingleKeyWidth => "Single key width",
                Str::CalRulerHint => "Left edge of leftmost key to right edge of rightmost key.",
                Str::CalApplySize => "Apply size",
                Str::CalMmError => {
                    "Enter total width and single key width > 0; total width must be greater than single key width."
                }

                // Studio Home
                Str::StudioNarrowNotice => {
                    "Studio is only available on a laptop screen (minimum width 1024 px)."
                }
                Str::OpenPracticePhone => "Open Practice (Phone)",
                Str::PhoneView => "Phone view",
                Str::ConnectPhoneAria => "Connect phone",
                Str::LoadingPhoneAddress => "Loading phone address…",
                Str::QrAlt => "QR code to open KaliTune on your phone",
                Str::OpenOnPhoneTitle => "Open on phone (same Wi-Fi)",
                Str::ConnectHint => {
                    "Scan the QR code or type the address above in your phone's browser. Drag an audio file (.mp3, .m4a, .ogg, .wav) onto a song row to attach a backing track."
                }
                Str::SongListTitle => "Songs",
                Str::DropTip => "Drag an audio file onto a song row",
                Str::StudioEmptySongs => {
                    "No songs yet. Create your first song using the form on the right."
                }
                Str::ColTitle => "Title",
                Str::ColArtist => "Artist",
                Str::ColBpm => "BPM",
                Str::ColKeys => "Keys",
                Str::ColBacking => "Backing",
                Str::ColActions => "Actions",
                Str::AudioBadgeTitle => "Has backing audio",
                Str::AudioBadgeYes => "♪ Yes",
                Str::AttachAudioTitle => "Choose an audio file to attach",
                Str::AttachAudioLabel => "+ Audio",
                Str::Edit => "Edit",
                Str::TryOnPhone => "Try on phone",
                Str::Sending => "Sending…",
                Str::Rename => "Rename",
                Str::NoAudioDropped => "No audio file was dropped.",
                Str::NewSong => "New song",
                Str::TitlePlaceholder => "e.g. Twinkle Star",
                Str::TempoBpm => "Tempo (BPM)",
                Str::NumberTabOptional => "Number tab (optional)",
                Str::TabPlaceholder => "Example: 1 1 5 5 6 6 5:2",
                Str::EmptyTabNote => {
                    "Empty tab: starts with one placeholder note, edit in the editor"
                }
                Str::Creating => "Creating…",
                Str::CreateSong => "Create song",
                Str::ConfirmDeleteTitle => "Confirm delete",
                Str::RenameSongTitle => "Rename song",
                Str::ArtistOptional => "Artist (optional)",
                Str::AttachAsTitle => "Attach as:",
                Str::Uploading => "Uploading…",

                // Validasi form / file klien
                Str::ErrTitleRequired => "Title is required.",
                Str::ErrBpmNotNumber => "Tempo must be a number between 20 and 300 BPM.",
                Str::ErrBpmRange => "Tempo must be between 20 and 300 BPM.",
                Str::ErrKeysInvalid => "Key count must be 10 or 17.",
                Str::ErrAudioTooLarge => "File too large (max 50 MB).",
                Str::ErrAudioEmpty => "Audio file is empty.",
                Str::ErrAudioFormat => "Unsupported audio format. Use .mp3, .m4a, .ogg, or .wav.",

                // Galat jaringan / server umum
                Str::ErrPhoneConnect => {
                    "Can't reach the laptop. Make sure kalitune is running and your phone is on the same Wi-Fi."
                }
                Str::ErrStudioConnect => {
                    "Can't reach the KaliTune server. Make sure kalitune is running."
                }
                Str::ErrLaptopGeneric => "The laptop returned an error.",
                Str::ErrSongNotFound => "Song not found.",
                Str::ErrConflict => "This song was changed elsewhere. Reload first.",

                // Studio Editor
                Str::SongTitleAria => "Song title",
                Str::ArtistAria => "Artist",
                Str::PlayPauseTitle => "Play / Pause (Space)",
                Str::StudioPlay => "Play",
                Str::SelectBackingAria => "Select backing track",
                Str::Grid => "Grid",
                Str::BeatGridAria => "Beat grid",
                Str::UndoTitle => "Undo (Ctrl+Z)",
                Str::Undo => "Undo",
                Str::RedoTitle => "Redo (Ctrl+Y / Ctrl+Shift+Z)",
                Str::Redo => "Redo",
                Str::SaveTitle => "Save (Ctrl+S)",
                Str::Tools => "Tools",
                Str::SongSaved => "Song saved.",
                Str::SongSavedPitchCleared => {
                    "Song saved. Undo history was cleared after the backing pitch changed."
                }
                Str::Reloading => "Reloading…",
                Str::ReloadDiscard => "Reload (discard changes)",
                Str::SaveWithoutPitch => "Save without shifting the backing",
                Str::ReloadedFromServer => "Song reloaded from server.",
                Str::ScrollTimelineAria => "Scroll timeline",
                Str::ZoomOutAria => "Zoom out",
                Str::ZoomInAria => "Zoom in",
                Str::UnsavedChangesTitle => "Unsaved changes",
                Str::DiscardChangesPrompt => "Discard unsaved changes?",
                Str::DiscardAndBack => "Discard & go back",
                Str::DeleteBackingTitle => "Delete backing",

                // Panel Alat (Tools)
                Str::SongToolsAria => "Song tools",
                Str::TempoBpmAria => "Tempo BPM",
                Str::TapTempo => "Tap tempo",
                Str::TapAgain => "Tap again to measure tempo…",
                Str::AudioOffset => "Audio offset",
                Str::AudioOffsetAria => "Audio offset (seconds)",
                Str::UnitSec => "sec",
                Str::Transpose => "Transpose",
                Str::TransposeDownAria => "Transpose down 1 semitone",
                Str::TransposeUpAria => "Transpose up 1 semitone",
                Str::TransposeFfmpegNote => "Backing pitch shifts on save (requires ffmpeg)",
                Str::Quantize => "Quantize",
                Str::QuantizeGridAria => "Quantize grid",
                Str::SnapToGrid => "Snap to grid",
                Str::QuantizedOk => "Notes snapped to grid.",
                Str::QuantizedAlready => "All notes are already on the grid.",
                Str::NumberTab => "Number tab",
                Str::ExportTab => "Export tab",
                Str::ExportedTabAria => "Exported tab",
                Str::Copy => "Copy",
                Str::DownloadTxt => "Download .txt",
                Str::TabCopied => "Tab copied.",
                Str::CopyManual => "Copy manually (Ctrl+C)",
                Str::DownloadFailed => "Failed to download tab file.",
                Str::ImportTab => "Import tab",
                Str::ImportTabAria => "Import number tab",
                Str::ReplaceAllNotes => "Replace all notes",
                Str::InsertAtPlayhead => "Insert at playhead",
                Str::PasteTabFirst => "Paste a number tab first.",
                Str::TabNoValidNotes => "Tab contains no valid notes.",
                Str::Sections => "Sections",
                Str::AddAtPlayhead => "Add at playhead",
                Str::NoSectionsYet => "No section markers yet.",
                Str::JumpToSectionTitle => "Jump to this section",
                Str::DeleteSectionAria => "Delete section",
                Str::TrackNone => "None",
                Str::ReplaceFile => "Replace file",
                Str::AttachFile => "Attach file",
                Str::NewBackingNeedsShift => {
                    "New backing isn't pitch-shifted yet; save to shift it."
                }
            },
            Lang::Id => match msg {
                // Umum / navigasi
                Str::Back => "Kembali",
                Str::BackArrow => "← Kembali",
                Str::Cancel => "Batal",
                Str::Save => "Simpan",
                Str::Saving => "Menyimpan…",
                Str::Delete => "Hapus",
                Str::Deleting => "Menghapus…",
                Str::Done => "Selesai",
                Str::Reset => "Reset",
                Str::TryAgain => "Coba lagi",
                Str::DismissMessage => "Tutup pesan",
                Str::PageNotFound => "Halaman tidak ditemukan.",
                Str::LoadingSongs => "Memuat lagu…",
                Str::LoadingSong => "Memuat lagu…",
                Str::NoSongsYet => "Belum ada lagu.",
                Str::HasBackingTag => "ada iringan",
                Str::StudioLaptopLink => "Studio (laptop)",
                Str::DeletedOnLaptop => "Lagu ini dihapus di laptop.",

                // Latihan (HP)
                Str::Play => "Main",
                Str::Pause => "Jeda",
                Str::Restart => "Ulang",
                Str::ModeWait => "Mode: tunggu",
                Str::ModeRun => "Mode: jalan",
                Str::Tempo => "Tempo",
                Str::SoundOn => "Suara: nyala",
                Str::SoundOff => "Suara: mati",
                Str::Backing => "Iringan",
                Str::Original => "Asli",
                Str::Instrumental => "Tanpa vokal",
                Str::Off => "Mati",
                Str::BackingVolume => "Volume iringan",
                Str::Section => "Bagian",
                Str::SetAbFromSection => "Set A/B dari bagian",
                Str::Calibrate => "Kalibrasi",
                Str::Loop => "Loop",
                Str::ExitFullScreen => "Keluar layar penuh",
                Str::FullScreen => "Layar penuh",
                Str::Hide => "Sembunyikan",
                Str::Show => "Tampilkan",
                Str::SetA => "Set A",
                Str::SetB => "Set B",
                Str::ClearLoop => "Hapus loop",
                Str::SpeedUpEachLoop => "Tempo naik tiap putaran",
                Str::BackingLatency => "Latensi iringan",
                Str::LatencyHint => "Naikkan kalau suara terdengar terlambat (speaker Bluetooth)",
                Str::WaitPrompt => "Petik not kuning, lalu ketuk layar / spasi",
                Str::AudioLoadFailed => "Iringan gagal dimuat",
                Str::AudioBlockedTap => "Iringan tidak bisa diputar — ketuk Main lagi",
                Str::AudioBlockedClick => "Iringan tidak bisa diputar — klik Putar lagi",

                // Panel kalibrasi
                Str::CalCardLine1 => "Tempel kartu ATM/KTP di sini",
                Str::CalCardLine2 => "lalu samakan ukurannya",
                Str::CalExpand => "Buka",
                Str::CalMinimize => "Kecilkan",
                Str::CalIntro => {
                    "Letakkan HP di belakang kalimba. Geser di layar untuk memindah bilah. Tarik bulatan kuning kiri/kanan sampai tiap jalur pas di belakang bilah aslinya. Garis putih = ujung bilah tempat dipetik."
                }
                Str::CalKeyCount => "Jumlah bilah",
                Str::CalTotalWidth => "Lebar total",
                Str::CalAriaWidthDec => "Kurangi lebar total",
                Str::CalAriaWidthInc => "Tambah lebar total",
                Str::CalShift => "Geser",
                Str::CalAriaShiftLeft => "Geser ke kiri",
                Str::CalAriaShiftRight => "Geser ke kanan",
                Str::CalPluckLine => "Garis petik",
                Str::CalAriaLineUp => "Garis petik naik",
                Str::CalAriaLineDown => "Garis petik turun",
                Str::CalKeyWidth => "Lebar bilah",
                Str::CalNoteSpacing => "Jarak not",
                Str::CalOrder => "Urutan",
                Str::CalFlip => "Balik kiri–kanan",
                Str::CalPerKey => "Per bilah",
                Str::CalAdjustPerKey => "Atur per bilah",
                Str::CalZeroPerKey => "Nol-kan per bilah",
                Str::CalTapLane => "Ketuk sebuah jalur di layar",
                Str::CalAriaTineLeft => "Geser bilah terpilih ke kiri",
                Str::CalAriaTineRight => "Geser bilah terpilih ke kanan",
                Str::CalRealSize => "Ukuran asli (mm)",
                Str::CalStep1 => {
                    "1. Tempel kartu ATM/KTP di kotak kuning, geser slider sampai ukurannya sama persis."
                }
                Str::CalScreenScale => "Takar layar",
                Str::CalStep2 => "2. Ukur kalimbamu pakai penggaris.",
                Str::CalLeftToRight => "Tepi kiri → kanan",
                Str::CalSingleKeyWidth => "Lebar 1 bilah",
                Str::CalRulerHint => {
                    "Tepi kiri bilah paling kiri sampai tepi kanan bilah paling kanan."
                }
                Str::CalApplySize => "Terapkan ukuran",
                Str::CalMmError => {
                    "Isi lebar total dan lebar 1 bilah dengan angka > 0; lebar total harus lebih besar dari lebar 1 bilah."
                }

                // Studio Home
                Str::StudioNarrowNotice => {
                    "Studio hanya tersedia di layar laptop (lebar minimal 1024 px)."
                }
                Str::OpenPracticePhone => "Buka Latihan (HP)",
                Str::PhoneView => "Tampilan HP",
                Str::ConnectPhoneAria => "Hubungkan HP",
                Str::LoadingPhoneAddress => "Memuat alamat HP…",
                Str::QrAlt => "Kode QR untuk membuka KaliTune di HP",
                Str::OpenOnPhoneTitle => "Buka di HP (Wi-Fi yang sama)",
                Str::ConnectHint => {
                    "Pindai kode QR atau ketik alamat di atas pada browser HP. Seret file audio (.mp3, .m4a, .ogg, .wav) ke baris lagu untuk memasang iringan."
                }
                Str::SongListTitle => "Daftar lagu",
                Str::DropTip => "Seret file audio ke baris lagu",
                Str::StudioEmptySongs => {
                    "Belum ada lagu. Buat lagu pertama di formulir sebelah kanan."
                }
                Str::ColTitle => "Judul",
                Str::ColArtist => "Artis",
                Str::ColBpm => "BPM",
                Str::ColKeys => "Bilah",
                Str::ColBacking => "Iringan",
                Str::ColActions => "Aksi",
                Str::AudioBadgeTitle => "Ada audio iringan",
                Str::AudioBadgeYes => "♪ Ada",
                Str::AttachAudioTitle => "Pilih file audio untuk dipasang",
                Str::AttachAudioLabel => "+ Audio",
                Str::Edit => "Edit",
                Str::TryOnPhone => "Coba di HP",
                Str::Sending => "Mengirim…",
                Str::Rename => "Ganti nama",
                Str::NoAudioDropped => "Tidak ada file audio yang dijatuhkan.",
                Str::NewSong => "Lagu baru",
                Str::TitlePlaceholder => "Mis. Twinkle Star",
                Str::TempoBpm => "Tempo (BPM)",
                Str::NumberTabOptional => "Tab angka (opsional)",
                Str::TabPlaceholder => "Contoh: 1 1 5 5 6 6 5:2",
                Str::EmptyTabNote => "Tab kosong: dibuat satu not awal, ganti di editor",
                Str::Creating => "Membuat…",
                Str::CreateSong => "Buat lagu",
                Str::ConfirmDeleteTitle => "Konfirmasi hapus",
                Str::RenameSongTitle => "Ganti nama lagu",
                Str::ArtistOptional => "Artis (opsional)",
                Str::AttachAsTitle => "Pasang sebagai:",
                Str::Uploading => "Mengunggah…",

                // Validasi form / file klien
                Str::ErrTitleRequired => "Judul wajib diisi.",
                Str::ErrBpmNotNumber => "Tempo harus berupa angka antara 20 dan 300 BPM.",
                Str::ErrBpmRange => "Tempo harus antara 20 dan 300 BPM.",
                Str::ErrKeysInvalid => "Jumlah bilah harus 10 atau 17.",
                Str::ErrAudioTooLarge => "File terlalu besar (maks 50 MB)",
                Str::ErrAudioEmpty => "File audio kosong.",
                Str::ErrAudioFormat => {
                    "Format audio tidak didukung. Gunakan .mp3, .m4a, .ogg, atau .wav."
                }

                // Galat jaringan / server umum
                Str::ErrPhoneConnect => {
                    "Tidak bisa terhubung ke laptop. Pastikan kalitune jalan dan HP di Wi-Fi yang sama."
                }
                Str::ErrStudioConnect => {
                    "Tidak bisa terhubung ke server KaliTune. Pastikan kalitune sedang berjalan."
                }
                Str::ErrLaptopGeneric => "Laptop mengirim galat.",
                Str::ErrSongNotFound => "Lagu tidak ditemukan.",
                Str::ErrConflict => "Lagu sudah diubah di tempat lain. Muat ulang dulu.",

                // Studio Editor
                Str::SongTitleAria => "Judul lagu",
                Str::ArtistAria => "Artis",
                Str::PlayPauseTitle => "Putar / Jeda (Spasi)",
                Str::StudioPlay => "Putar",
                Str::SelectBackingAria => "Pilih iringan",
                Str::Grid => "Grid",
                Str::BeatGridAria => "Grid ketukan",
                Str::UndoTitle => "Urungkan (Ctrl+Z)",
                Str::Undo => "Urungkan",
                Str::RedoTitle => "Ulangi (Ctrl+Y / Ctrl+Shift+Z)",
                Str::Redo => "Ulangi",
                Str::SaveTitle => "Simpan (Ctrl+S)",
                Str::Tools => "Alat",
                Str::SongSaved => "Lagu tersimpan.",
                Str::SongSavedPitchCleared => {
                    "Lagu tersimpan. Riwayat urungkan dikosongkan setelah nada iringan berubah."
                }
                Str::Reloading => "Memuat ulang…",
                Str::ReloadDiscard => "Muat ulang (buang perubahan)",
                Str::SaveWithoutPitch => "Simpan tanpa menggeser iringan",
                Str::ReloadedFromServer => "Lagu dimuat ulang dari server.",
                Str::ScrollTimelineAria => "Gulir lini waktu",
                Str::ZoomOutAria => "Perkecil zoom",
                Str::ZoomInAria => "Perbesar zoom",
                Str::UnsavedChangesTitle => "Perubahan belum disimpan",
                Str::DiscardChangesPrompt => "Buang perubahan yang belum disimpan?",
                Str::DiscardAndBack => "Buang & kembali",
                Str::DeleteBackingTitle => "Hapus iringan",

                // Panel Alat (Tools)
                Str::SongToolsAria => "Alat lagu",
                Str::TempoBpmAria => "Tempo BPM",
                Str::TapTempo => "Ketuk tempo",
                Str::TapAgain => "Ketuk lagi untuk hitung tempo…",
                Str::AudioOffset => "Offset audio",
                Str::AudioOffsetAria => "Offset audio (detik)",
                Str::UnitSec => "detik",
                Str::Transpose => "Transposisi",
                Str::TransposeDownAria => "Turunkan 1 semitone",
                Str::TransposeUpAria => "Naikkan 1 semitone",
                Str::TransposeFfmpegNote => {
                    "Nada iringan ikut digeser saat disimpan (butuh ffmpeg)"
                }
                Str::Quantize => "Kuantisasi",
                Str::QuantizeGridAria => "Grid kuantisasi",
                Str::SnapToGrid => "Rapikan ke grid",
                Str::QuantizedOk => "Not dirapikan ke grid.",
                Str::QuantizedAlready => "Semua not sudah sejajar grid.",
                Str::NumberTab => "Tab angka",
                Str::ExportTab => "Ekspor tab",
                Str::ExportedTabAria => "Hasil ekspor tab",
                Str::Copy => "Salin",
                Str::DownloadTxt => "Unduh .txt",
                Str::TabCopied => "Tab disalin.",
                Str::CopyManual => "Salin manual (Ctrl+C)",
                Str::DownloadFailed => "Gagal mengunduh file tab.",
                Str::ImportTab => "Impor tab",
                Str::ImportTabAria => "Impor tab angka",
                Str::ReplaceAllNotes => "Ganti semua not",
                Str::InsertAtPlayhead => "Tambahkan di playhead",
                Str::PasteTabFirst => "Tempel tab angka terlebih dahulu.",
                Str::TabNoValidNotes => "Tab tidak berisi not yang valid.",
                Str::Sections => "Bagian",
                Str::AddAtPlayhead => "Tambah di playhead",
                Str::NoSectionsYet => "Belum ada penanda bagian.",
                Str::JumpToSectionTitle => "Lompat ke bagian ini",
                Str::DeleteSectionAria => "Hapus bagian",
                Str::TrackNone => "Belum ada",
                Str::ReplaceFile => "Ganti file",
                Str::AttachFile => "Pasang file",
                Str::NewBackingNeedsShift => {
                    "Nada iringan baru belum digeser; simpan untuk menggesernya."
                }
            },
        }
    }

    /// Format teks berparameter untuk varian `Fmt`; kompilator menjamin kedua bahasa lengkap.
    pub fn fmt(self, msg: Fmt<'_>) -> String {
        match self {
            Lang::En => match msg {
                Fmt::Keys(k) => format!("{k} keys"),
                Fmt::SongForKeys(k) => format!("This song is for {k} keys"),
                Fmt::MissingTineNotes(n, k) => {
                    if n == 1 {
                        format!("1 note not on {k}-key kalimba (skipped)")
                    } else {
                        format!("{n} notes not on {k}-key kalimba (skipped)")
                    }
                }
                Fmt::CalSelectedTine { index, digit, dx } => match digit {
                    Some(d) => format!("Key {index} (note {d}): {dx:+} px"),
                    None => format!("Key {index}: {dx:+} px"),
                },
                Fmt::DebugDrift { drift, max, n } => {
                    format!("drift {drift:+.1} ms · max {max:.1} ms · n {n}")
                }
                Fmt::DeleteConfirm(title) => {
                    format!("Delete \"{title}\"? This cannot be undone.")
                }
                Fmt::SongDeleted(title) => format!("Deleted \"{title}\"."),
                Fmt::SongUpdated(title) => format!("Updated \"{title}\"."),
                Fmt::SentToPhone(title) => format!("Sent \"{title}\" to phone."),
                Fmt::AudioAttached { kind, title } => {
                    format!("Attached {} audio to \"{title}\".", self.audio_kind(kind))
                }
                Fmt::BackingUpdated(kind) => format!("{} backing updated.", self.audio_kind(kind)),
                Fmt::BackingDeleted(kind) => format!("{} backing deleted.", self.audio_kind(kind)),
                Fmt::DeleteBackingPrompt(kind) => format!(
                    "Delete {} backing? The audio file will be removed from this song.",
                    self.audio_kind(kind)
                ),
                Fmt::NoteCount(n) => {
                    if n == 1 {
                        "1 note".to_string()
                    } else {
                        format!("{n} notes")
                    }
                }
                Fmt::SelectedCount(n) => format!("{n} selected"),
                Fmt::BeatPos(b) => format!("Beat {b:.2}"),
                Fmt::OctaveRejected { count, up } => {
                    let dir = if up { "up" } else { "down" };
                    if count == 1 {
                        format!("1 note couldn't move {dir} an octave (out of key range).")
                    } else {
                        format!("{count} notes couldn't move {dir} an octave (out of key range).")
                    }
                }
                Fmt::TapMeasured(bpm) => format!("Measured: {bpm} BPM (applies after 2s pause)"),
                Fmt::TapApplied(bpm) => format!("Applied: {bpm} BPM"),
                Fmt::TransposeResult {
                    snapped,
                    octave_moved,
                } => format!("{snapped} snapped to nearest key, {octave_moved} moved by octave"),
                Fmt::ExportSkipped(n) => {
                    if n == 1 {
                        "1 out-of-range note couldn't be exported to tab.".to_string()
                    } else {
                        format!("{n} out-of-range notes couldn't be exported to tab.")
                    }
                }
                Fmt::DownloadingFile(name) => format!("Downloading {name}."),
                Fmt::ImportNoMatch(missing) => {
                    format!("No matching notes ({missing} skipped as out of range).")
                }
                Fmt::ImportInserted {
                    count,
                    playhead,
                    skipped,
                } => {
                    let noun = if count == 1 { "note" } else { "notes" };
                    if skipped > 0 {
                        format!(
                            "Inserted {count} {noun} at beat {playhead:.2} ({skipped} skipped)."
                        )
                    } else {
                        format!("Inserted {count} {noun} at beat {playhead:.2}.")
                    }
                }
                Fmt::ImportReplaced { count, skipped } => {
                    let noun = if count == 1 { "note" } else { "notes" };
                    if skipped > 0 {
                        format!("Imported {count} {noun} ({skipped} skipped).")
                    } else {
                        format!("Imported {count} {noun}.")
                    }
                }
                Fmt::SectionDefaultName(n) => format!("Section {n}"),
                Fmt::SectionNameAria(n) => format!("Section {n} name"),
                Fmt::LaptopErrorWithMsg(m) => format!("The laptop returned an error: {m}"),
                Fmt::ServerErrorHttp(status) => format!("Server error (HTTP {status})."),
                Fmt::ServerErrorWithMsg(m) => format!("Server error: {m}"),
            },
            Lang::Id => match msg {
                Fmt::Keys(k) => format!("{k} bilah"),
                Fmt::SongForKeys(k) => format!("Lagu ini untuk {k} bilah"),
                Fmt::MissingTineNotes(n, k) => {
                    format!("{n} not tidak ada di kalimba {k} bilah (dilewati)")
                }
                Fmt::CalSelectedTine { index, digit, dx } => match digit {
                    Some(d) => format!("Bilah {index} (nada {d}): {dx:+} px"),
                    None => format!("Bilah {index}: {dx:+} px"),
                },
                Fmt::DebugDrift { drift, max, n } => {
                    format!("drift {drift:+.1} ms · maks {max:.1} ms · n {n}")
                }
                Fmt::DeleteConfirm(title) => {
                    format!("Hapus lagu \"{title}\"? Ini tidak bisa dibatalkan.")
                }
                Fmt::SongDeleted(title) => format!("Lagu \"{title}\" dihapus."),
                Fmt::SongUpdated(title) => format!("Lagu \"{title}\" diperbarui."),
                Fmt::SentToPhone(title) => format!("Mengirim \"{title}\" ke HP."),
                Fmt::AudioAttached { kind, title } => {
                    format!(
                        "Audio {} berhasil dipasang ke \"{title}\".",
                        self.audio_kind(kind)
                    )
                }
                Fmt::BackingUpdated(kind) => {
                    format!("Iringan {} diperbarui.", self.audio_kind(kind))
                }
                Fmt::BackingDeleted(kind) => format!("Iringan {} dihapus.", self.audio_kind(kind)),
                Fmt::DeleteBackingPrompt(kind) => format!(
                    "Hapus iringan {}? File audio akan dihapus dari lagu ini.",
                    self.audio_kind(kind)
                ),
                Fmt::NoteCount(n) => format!("{n} not"),
                Fmt::SelectedCount(n) => format!("{n} dipilih"),
                Fmt::BeatPos(b) => format!("Ketukan {b:.2}"),
                Fmt::OctaveRejected { count, up } => {
                    let arah = if up { "dinaikkan" } else { "diturunkan" };
                    format!("{count} not tidak bisa {arah} satu oktaf (keluar jangkauan bilah).")
                }
                Fmt::TapMeasured(bpm) => {
                    format!("Terukur: {bpm} BPM (diterapkan setelah jeda 2 dtk)")
                }
                Fmt::TapApplied(bpm) => format!("Diterapkan: {bpm} BPM"),
                Fmt::TransposeResult {
                    snapped,
                    octave_moved,
                } => format!(
                    "{snapped} not digeser ke bilah terdekat, {octave_moved} not dipindah oktaf"
                ),
                Fmt::ExportSkipped(n) => {
                    format!("{n} not di luar bilah tidak bisa ditulis ke tab.")
                }
                Fmt::DownloadingFile(name) => format!("Mengunduh {name}."),
                Fmt::ImportNoMatch(missing) => {
                    format!(
                        "Tidak ada not yang cocok ({missing} not dilewati karena di luar bilah)."
                    )
                }
                Fmt::ImportInserted {
                    count,
                    playhead,
                    skipped,
                } => {
                    if skipped > 0 {
                        format!(
                            "{count} not ditambahkan di ketukan {playhead:.2} ({skipped} not dilewati)."
                        )
                    } else {
                        format!("{count} not ditambahkan di ketukan {playhead:.2}.")
                    }
                }
                Fmt::ImportReplaced { count, skipped } => {
                    if skipped > 0 {
                        format!("{count} not diimpor ({skipped} not dilewati).")
                    } else {
                        format!("{count} not diimpor.")
                    }
                }
                Fmt::SectionDefaultName(n) => format!("Bagian {n}"),
                Fmt::SectionNameAria(n) => format!("Nama bagian {n}"),
                Fmt::LaptopErrorWithMsg(m) => format!("Laptop mengirim galat: {m}"),
                Fmt::ServerErrorHttp(status) => format!("Server mengirim galat (HTTP {status})."),
                Fmt::ServerErrorWithMsg(m) => format!("Server mengirim galat: {m}"),
            },
        }
    }

    pub fn audio_kind(self, kind: AudioKind) -> &'static str {
        match kind {
            AudioKind::Original => self.t(Str::Original),
            AudioKind::Backing => self.t(Str::Instrumental),
        }
    }
}

/// Varian pesan statis untuk seluruh antarmuka web.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Str {
    Back,
    BackArrow,
    Cancel,
    Save,
    Saving,
    Delete,
    Deleting,
    Done,
    Reset,
    TryAgain,
    DismissMessage,
    PageNotFound,
    LoadingSongs,
    LoadingSong,
    NoSongsYet,
    HasBackingTag,
    StudioLaptopLink,
    DeletedOnLaptop,

    Play,
    Pause,
    Restart,
    ModeWait,
    ModeRun,
    Tempo,
    SoundOn,
    SoundOff,
    Backing,
    Original,
    Instrumental,
    Off,
    BackingVolume,
    Section,
    SetAbFromSection,
    Calibrate,
    Loop,
    ExitFullScreen,
    FullScreen,
    Hide,
    Show,
    SetA,
    SetB,
    ClearLoop,
    SpeedUpEachLoop,
    BackingLatency,
    LatencyHint,
    WaitPrompt,
    AudioLoadFailed,
    AudioBlockedTap,
    AudioBlockedClick,

    CalCardLine1,
    CalCardLine2,
    CalExpand,
    CalMinimize,
    CalIntro,
    CalKeyCount,
    CalTotalWidth,
    CalAriaWidthDec,
    CalAriaWidthInc,
    CalShift,
    CalAriaShiftLeft,
    CalAriaShiftRight,
    CalPluckLine,
    CalAriaLineUp,
    CalAriaLineDown,
    CalKeyWidth,
    CalNoteSpacing,
    CalOrder,
    CalFlip,
    CalPerKey,
    CalAdjustPerKey,
    CalZeroPerKey,
    CalTapLane,
    CalAriaTineLeft,
    CalAriaTineRight,
    CalRealSize,
    CalStep1,
    CalScreenScale,
    CalStep2,
    CalLeftToRight,
    CalSingleKeyWidth,
    CalRulerHint,
    CalApplySize,
    CalMmError,

    StudioNarrowNotice,
    OpenPracticePhone,
    PhoneView,
    ConnectPhoneAria,
    LoadingPhoneAddress,
    QrAlt,
    OpenOnPhoneTitle,
    ConnectHint,
    SongListTitle,
    DropTip,
    StudioEmptySongs,
    ColTitle,
    ColArtist,
    ColBpm,
    ColKeys,
    ColBacking,
    ColActions,
    AudioBadgeTitle,
    AudioBadgeYes,
    AttachAudioTitle,
    AttachAudioLabel,
    Edit,
    TryOnPhone,
    Sending,
    Rename,
    NoAudioDropped,
    NewSong,
    TitlePlaceholder,
    TempoBpm,
    NumberTabOptional,
    TabPlaceholder,
    EmptyTabNote,
    Creating,
    CreateSong,
    ConfirmDeleteTitle,
    RenameSongTitle,
    ArtistOptional,
    AttachAsTitle,
    Uploading,

    ErrTitleRequired,
    ErrBpmNotNumber,
    ErrBpmRange,
    ErrKeysInvalid,
    ErrAudioTooLarge,
    ErrAudioEmpty,
    ErrAudioFormat,

    ErrPhoneConnect,
    ErrStudioConnect,
    ErrLaptopGeneric,
    ErrSongNotFound,
    ErrConflict,

    SongTitleAria,
    ArtistAria,
    PlayPauseTitle,
    StudioPlay,
    SelectBackingAria,
    Grid,
    BeatGridAria,
    UndoTitle,
    Undo,
    RedoTitle,
    Redo,
    SaveTitle,
    Tools,
    SongSaved,
    SongSavedPitchCleared,
    Reloading,
    ReloadDiscard,
    SaveWithoutPitch,
    ReloadedFromServer,
    ScrollTimelineAria,
    ZoomOutAria,
    ZoomInAria,
    UnsavedChangesTitle,
    DiscardChangesPrompt,
    DiscardAndBack,
    DeleteBackingTitle,

    SongToolsAria,
    TempoBpmAria,
    TapTempo,
    TapAgain,
    AudioOffset,
    AudioOffsetAria,
    UnitSec,
    Transpose,
    TransposeDownAria,
    TransposeUpAria,
    TransposeFfmpegNote,
    Quantize,
    QuantizeGridAria,
    SnapToGrid,
    QuantizedOk,
    QuantizedAlready,
    NumberTab,
    ExportTab,
    ExportedTabAria,
    Copy,
    DownloadTxt,
    TabCopied,
    CopyManual,
    DownloadFailed,
    ImportTab,
    ImportTabAria,
    ReplaceAllNotes,
    InsertAtPlayhead,
    PasteTabFirst,
    TabNoValidNotes,
    Sections,
    AddAtPlayhead,
    NoSectionsYet,
    JumpToSectionTitle,
    DeleteSectionAria,
    TrackNone,
    ReplaceFile,
    AttachFile,
    NewBackingNeedsShift,
}

/// Varian pesan berparameter untuk antarmuka web.
#[derive(Clone, Copy, Debug)]
pub enum Fmt<'a> {
    Keys(u8),
    SongForKeys(u8),
    MissingTineNotes(usize, u8),
    CalSelectedTine {
        index: usize,
        digit: Option<u8>,
        dx: f64,
    },
    DebugDrift {
        drift: f64,
        max: f64,
        n: u32,
    },
    DeleteConfirm(&'a str),
    SongDeleted(&'a str),
    SongUpdated(&'a str),
    SentToPhone(&'a str),
    AudioAttached {
        kind: AudioKind,
        title: &'a str,
    },
    BackingUpdated(AudioKind),
    BackingDeleted(AudioKind),
    DeleteBackingPrompt(AudioKind),
    NoteCount(usize),
    SelectedCount(usize),
    BeatPos(f64),
    OctaveRejected {
        count: usize,
        up: bool,
    },
    TapMeasured(&'a str),
    TapApplied(&'a str),
    TransposeResult {
        snapped: usize,
        octave_moved: usize,
    },
    ExportSkipped(usize),
    DownloadingFile(&'a str),
    ImportNoMatch(usize),
    ImportInserted {
        count: usize,
        playhead: f64,
        skipped: usize,
    },
    ImportReplaced {
        count: usize,
        skipped: usize,
    },
    SectionDefaultName(usize),
    SectionNameAria(usize),
    LaptopErrorWithMsg(&'a str),
    ServerErrorHttp(u16),
    ServerErrorWithMsg(&'a str),
}

/// Deteksi bahasa awal: nilai tersimpan di `localStorage` dulu, lalu bahasa browser pertama
/// yang diawali subtag `id` atau `ms` -> Indonesia, selain itu -> Inggris.
pub fn detect(stored: Option<&str>, browser: &[String]) -> Lang {
    if let Some(lang) = stored.and_then(Lang::from_code) {
        return lang;
    }
    if let Some(first) = browser.iter().map(|s| s.trim()).find(|s| !s.is_empty()) {
        let primary = first.split(['-', '_']).next().unwrap_or("");
        if primary.eq_ignore_ascii_case("id") || primary.eq_ignore_ascii_case("ms") {
            return Lang::Id;
        }
    }
    Lang::En
}

/// Petakan kode galat stabil dari server (`{"code": "..."}`) ke pesan terlokalisasi.
/// Mengembalikan `None` untuk kode yang tidak dikenal.
pub fn server_code_message(lang: Lang, code: &str, raw: &str) -> Option<String> {
    let s = match (lang, code) {
        (Lang::En, "bad_id") => "Invalid song ID.".to_string(),
        (Lang::Id, "bad_id") => "ID lagu tidak valid.".to_string(),
        (Lang::En, "not_found") => lang.t(Str::ErrSongNotFound).to_string(),
        (Lang::Id, "not_found") => lang.t(Str::ErrSongNotFound).to_string(),
        (Lang::En, "conflict") => lang.t(Str::ErrConflict).to_string(),
        (Lang::Id, "conflict") => lang.t(Str::ErrConflict).to_string(),
        (Lang::En, "host_not_allowed") => "Host not allowed.".to_string(),
        (Lang::Id, "host_not_allowed") => "Host tidak diizinkan.".to_string(),
        (Lang::En, "content_type_json") => "Request must use application/json.".to_string(),
        (Lang::Id, "content_type_json") => "Content-Type harus application/json.".to_string(),
        (Lang::En, "content_type_audio") => lang.t(Str::ErrAudioFormat).to_string(),
        (Lang::Id, "content_type_audio") => lang.t(Str::ErrAudioFormat).to_string(),
        (Lang::En, "too_large") => lang.t(Str::ErrAudioTooLarge).to_string(),
        (Lang::Id, "too_large") => lang.t(Str::ErrAudioTooLarge).to_string(),
        (Lang::En, "empty_audio") => lang.t(Str::ErrAudioEmpty).to_string(),
        (Lang::Id, "empty_audio") => lang.t(Str::ErrAudioEmpty).to_string(),
        (Lang::En, "bad_rev") => "Invalid revision parameter.".to_string(),
        (Lang::Id, "bad_rev") => "Parameter revisi tidak valid.".to_string(),
        (Lang::En, "bad_semitones") => "Semitones must be between -12 and 12.".to_string(),
        (Lang::Id, "bad_semitones") => "Semitones harus antara -12 dan 12.".to_string(),
        (Lang::En, "empty_title") => lang.t(Str::ErrTitleRequired).to_string(),
        (Lang::Id, "empty_title") => lang.t(Str::ErrTitleRequired).to_string(),
        (Lang::En, "empty_tab") => "Tab contains no playable notes.".to_string(),
        (Lang::Id, "empty_tab") => "Tab tidak berisi not yang bisa dimainkan.".to_string(),
        (Lang::En, "bad_audio_ext") => "Unsupported audio file extension.".to_string(),
        (Lang::Id, "bad_audio_ext") => "Ekstensi audio tidak didukung.".to_string(),
        (Lang::En, "bad_audio_file") => "Invalid audio file name.".to_string(),
        (Lang::Id, "bad_audio_file") => "Nama file audio tidak valid.".to_string(),
        (Lang::En, "pitch_shift_failed") => {
            let detail = raw
                .strip_prefix("Audio pitch shift failed: ")
                .unwrap_or(raw)
                .trim();
            if detail.is_empty() {
                "Audio pitch shift failed.".to_string()
            } else {
                format!("Audio pitch shift failed: {detail}")
            }
        }
        (Lang::Id, "pitch_shift_failed") => {
            let detail = raw
                .strip_prefix("Audio pitch shift failed: ")
                .unwrap_or(raw)
                .trim();
            if detail.is_empty() {
                "Nada audio tidak bisa digeser.".to_string()
            } else if detail == "ffmpeg not found" {
                "Nada audio tidak bisa digeser: ffmpeg tidak ditemukan".to_string()
            } else if detail == "ffmpeg timed out" {
                "Nada audio tidak bisa digeser: ffmpeg terlalu lama".to_string()
            } else {
                format!("Nada audio tidak bisa digeser: {detail}")
            }
        }
        (Lang::En, "invalid") => {
            if raw.trim().is_empty() {
                "Invalid data.".to_string()
            } else {
                format!("Invalid data: {raw}")
            }
        }
        (Lang::Id, "invalid") => {
            if raw.trim().is_empty() {
                "Data tidak valid.".to_string()
            } else {
                format!("Data tidak valid: {raw}")
            }
        }
        (Lang::En, "io") => {
            if raw.trim().is_empty() {
                "Disk error.".to_string()
            } else {
                format!("Disk error: {raw}")
            }
        }
        (Lang::Id, "io") => {
            if raw.trim().is_empty() {
                "Kesalahan disk.".to_string()
            } else {
                format!("Kesalahan disk: {raw}")
            }
        }
        _ => return None,
    };
    Some(s)
}

/// Format galat `SongError` dari `kalitune-core` sesuai bahasa aktif.
#[allow(dead_code)]
pub fn song_error_message(lang: Lang, err: &SongError) -> String {
    match (lang, err) {
        (Lang::En, SongError::Json(e)) => format!("Invalid JSON: {e}"),
        (Lang::Id, SongError::Json(e)) => format!("JSON tidak valid: {e}"),
        (Lang::En, SongError::UnsupportedFormat(v)) => {
            format!("Unsupported song.json format {v}.")
        }
        (Lang::Id, SongError::UnsupportedFormat(v)) => {
            format!("Format song.json {v} tidak didukung.")
        }
        (Lang::En, SongError::BpmOutOfRange) => lang.t(Str::ErrBpmRange).to_string(),
        (Lang::Id, SongError::BpmOutOfRange) => lang.t(Str::ErrBpmRange).to_string(),
        (Lang::En, SongError::UnsupportedKeys) => lang.t(Str::ErrKeysInvalid).to_string(),
        (Lang::Id, SongError::UnsupportedKeys) => lang.t(Str::ErrKeysInvalid).to_string(),
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use leptos::prelude::*;
    use wasm_bindgen::JsCast;
    use web_sys::{Event, HtmlElement};

    use super::{KEY_LANG, Lang, detect};
    use crate::storage;

    fn read_browser_langs() -> Vec<String> {
        let Some(win) = web_sys::window() else {
            return Vec::new();
        };
        let nav = win.navigator();
        let mut out = Vec::new();
        if let Some(primary) = nav.language()
            && !primary.trim().is_empty()
        {
            out.push(primary);
        }
        let arr = nav.languages();
        for i in 0..arr.length() {
            if let Some(s) = arr.get(i).as_string()
                && !s.trim().is_empty()
            {
                out.push(s);
            }
        }
        out
    }

    fn set_html_lang(lang: Lang) {
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = el.set_attribute("lang", lang.code());
        }
    }

    /// Konteks bahasa reaktif di akar aplikasi.
    #[derive(Clone, Copy)]
    pub struct LangCtx(pub RwSignal<Lang>);

    impl LangCtx {
        pub fn init() -> Self {
            let stored = storage::load_str(KEY_LANG);
            let browser = read_browser_langs();
            let initial = detect(stored.as_deref(), &browser);
            set_html_lang(initial);
            let sig = RwSignal::new(initial);
            Effect::new(move |_| {
                set_html_lang(sig.get());
            });
            LangCtx(sig)
        }

        pub fn get(self) -> Lang {
            self.0.get()
        }

        pub fn get_untracked(self) -> Lang {
            self.0.get_untracked()
        }

        pub fn set(self, lang: Lang) {
            self.0.set(lang);
            storage::save_str(KEY_LANG, lang.code());
        }
    }

    pub fn use_lang() -> LangCtx {
        expect_context::<LangCtx>()
    }

    /// Pemilih bahasa `<select>` berlabel `"Language / Bahasa"`.
    #[component]
    pub fn LangPicker(#[prop(optional)] compact: bool) -> impl IntoView {
        let lang = use_lang();
        let on_change = move |ev: Event| {
            if let Some(next) = Lang::from_code(&event_target_value(&ev)) {
                lang.set(next);
            }
            if let Some(el) = ev.target().and_then(|t| t.dyn_into::<HtmlElement>().ok()) {
                let _ = el.blur();
            }
        };
        let cls = if compact {
            "tempo lang-pick"
        } else {
            "lang-pick"
        };
        view! {
            <label class=cls>
                <span class="lang-pick-label">"Language / Bahasa"</span>
                <select
                    aria-label="Language / Bahasa"
                    prop:value=move || lang.get().code()
                    on:change=on_change
                >
                    <option value="en">"English"</option>
                    <option value="id">"Bahasa Indonesia"</option>
                </select>
            </label>
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm::{LangCtx, LangPicker, use_lang};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_code_and_code_roundtrip() {
        assert_eq!(Lang::En.code(), "en");
        assert_eq!(Lang::Id.code(), "id");
        assert_eq!(Lang::from_code("en"), Some(Lang::En));
        assert_eq!(Lang::from_code("id"), Some(Lang::Id));
        assert_eq!(Lang::from_code(" EN "), Some(Lang::En));
        assert_eq!(Lang::from_code("ID"), Some(Lang::Id));
        assert_eq!(Lang::from_code("ms"), None);
        assert_eq!(Lang::from_code("fr"), None);
        assert_eq!(Lang::from_code(""), None);
    }

    #[test]
    fn detect_uses_stored_then_browser() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();

        // Stored wins over browser
        assert_eq!(detect(Some("en"), &s(&["id-ID"])), Lang::En);
        assert_eq!(detect(Some("id"), &s(&["en-US"])), Lang::Id);

        // Invalid stored falls through to browser
        assert_eq!(detect(Some("fr"), &s(&["id-ID"])), Lang::Id);
        assert_eq!(detect(Some(""), &s(&["en-US"])), Lang::En);

        // Browser detection
        assert_eq!(detect(None, &s(&["id"])), Lang::Id);
        assert_eq!(detect(None, &s(&["id-ID", "en-US"])), Lang::Id);
        assert_eq!(detect(None, &s(&["ms-MY"])), Lang::Id);
        assert_eq!(detect(None, &s(&["ms_SG"])), Lang::Id);
        assert_eq!(detect(None, &s(&["en-US", "id-ID"])), Lang::En);
        assert_eq!(detect(None, &s(&["ja-JP"])), Lang::En);
        assert_eq!(detect(None, &[]), Lang::En);
    }

    #[test]
    fn formatted_messages_in_both_languages() {
        assert_eq!(Lang::En.fmt(Fmt::Keys(17)), "17 keys");
        assert_eq!(Lang::Id.fmt(Fmt::Keys(17)), "17 bilah");

        assert_eq!(
            Lang::En.fmt(Fmt::DeleteConfirm("Twinkle")),
            "Delete \"Twinkle\"? This cannot be undone."
        );
        assert_eq!(
            Lang::Id.fmt(Fmt::DeleteConfirm("Twinkle")),
            "Hapus lagu \"Twinkle\"? Ini tidak bisa dibatalkan."
        );

        assert_eq!(
            Lang::En.fmt(Fmt::MissingTineNotes(1, 10)),
            "1 note not on 10-key kalimba (skipped)"
        );
        assert_eq!(
            Lang::En.fmt(Fmt::MissingTineNotes(3, 10)),
            "3 notes not on 10-key kalimba (skipped)"
        );
        assert_eq!(
            Lang::Id.fmt(Fmt::MissingTineNotes(3, 10)),
            "3 not tidak ada di kalimba 10 bilah (dilewati)"
        );

        assert_eq!(
            Lang::En.fmt(Fmt::TransposeResult {
                snapped: 2,
                octave_moved: 1,
            }),
            "2 snapped to nearest key, 1 moved by octave"
        );
        assert_eq!(
            Lang::Id.fmt(Fmt::TransposeResult {
                snapped: 2,
                octave_moved: 1,
            }),
            "2 not digeser ke bilah terdekat, 1 not dipindah oktaf"
        );

        assert_eq!(
            Lang::En.fmt(Fmt::CalSelectedTine {
                index: 1,
                digit: Some(2),
                dx: 3.0,
            }),
            "Key 1 (note 2): +3 px"
        );
        assert_eq!(
            Lang::Id.fmt(Fmt::CalSelectedTine {
                index: 1,
                digit: Some(2),
                dx: 3.0,
            }),
            "Bilah 1 (nada 2): +3 px"
        );
    }

    #[test]
    fn server_code_and_song_error_localization() {
        assert_eq!(
            server_code_message(Lang::En, "conflict", ""),
            Some("This song was changed elsewhere. Reload first.".to_string())
        );
        assert_eq!(
            server_code_message(Lang::Id, "conflict", ""),
            Some("Lagu sudah diubah di tempat lain. Muat ulang dulu.".to_string())
        );
        assert_eq!(
            server_code_message(
                Lang::Id,
                "pitch_shift_failed",
                "Audio pitch shift failed: ffmpeg not found"
            ),
            Some("Nada audio tidak bisa digeser: ffmpeg tidak ditemukan".to_string())
        );
        assert_eq!(
            server_code_message(
                Lang::En,
                "pitch_shift_failed",
                "Audio pitch shift failed: ffmpeg not found"
            ),
            Some("Audio pitch shift failed: ffmpeg not found".to_string())
        );
        assert_eq!(
            server_code_message(Lang::En, "unknown_future_code", "x"),
            None
        );

        assert_eq!(
            song_error_message(Lang::En, &SongError::BpmOutOfRange),
            "Tempo must be between 20 and 300 BPM."
        );
        assert_eq!(
            song_error_message(Lang::Id, &SongError::UnsupportedKeys),
            "Jumlah bilah harus 10 atau 17."
        );
    }
}
