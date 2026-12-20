//! Model lagu KaliTune dan format `song.json` v1.

use serde::{Deserialize, Serialize};
use std::fmt;

pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NoteFlags {
    #[serde(default)]
    pub snapped: bool,
    #[serde(default)]
    pub octave_moved: bool,
    #[serde(default)]
    pub transcribed: bool,
    #[serde(default)]
    pub edited: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub beat: f64,
    pub dur: f64,
    /// Pitch MIDI (C4 = 60).
    pub pitch: u8,
    #[serde(default)]
    pub flags: NoteFlags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioKind {
    Original,
    Backing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioTrack {
    pub kind: AudioKind,
    pub file: String,
    /// Pergeseran nada audio dalam semitone (-12..=12); 0 = asli.
    #[serde(default)]
    pub semitones: i8,
}

/// Penanda bagian lagu (mis. "Reff") pada posisi ketukan tertentu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub beat: f64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub format: u32,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub bpm: f64,
    pub offset_sec: f64,
    pub keys: u8,
    pub notes: Vec<Note>,
    pub audio: Vec<AudioTrack>,
    /// Revisi lagu; naik tiap simpan (pencegah tabrakan simpan).
    #[serde(default)]
    pub rev: u64,
    #[serde(default)]
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SongError {
    Json(String),
    UnsupportedFormat(u32),
    BpmOutOfRange,
    UnsupportedKeys,
}

impl fmt::Display for SongError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SongError::Json(e) => write!(f, "invalid JSON: {e}"),
            SongError::UnsupportedFormat(v) => write!(f, "unsupported song.json format {v}"),
            SongError::BpmOutOfRange => write!(f, "invalid song: bpm must be 20-300"),
            SongError::UnsupportedKeys => write!(f, "invalid song: keys must be 10 or 17"),
        }
    }
}

impl std::error::Error for SongError {}

impl Song {
    pub fn new(id: &str, title: &str, bpm: f64, keys: u8) -> Song {
        Song {
            format: FORMAT,
            id: id.to_string(),
            title: title.to_string(),
            artist: String::new(),
            bpm,
            offset_sec: 0.0,
            keys,
            notes: Vec::new(),
            audio: Vec::new(),
            rev: 0,
            sections: Vec::new(),
        }
    }

    pub fn from_json(s: &str) -> Result<Song, SongError> {
        let mut song: Song = serde_json::from_str(s).map_err(|e| SongError::Json(e.to_string()))?;
        if song.format != FORMAT {
            return Err(SongError::UnsupportedFormat(song.format));
        }
        if !(song.bpm >= 20.0 && song.bpm <= 300.0) {
            return Err(SongError::BpmOutOfRange);
        }
        if song.keys != 10 && song.keys != 17 {
            return Err(SongError::UnsupportedKeys);
        }
        song.sort_notes();
        Ok(song)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("Song is always serializable")
    }

    /// Urut berdasarkan `beat`, lalu `pitch`.
    pub fn sort_notes(&mut self) {
        self.notes
            .sort_by(|a, b| a.beat.total_cmp(&b.beat).then(a.pitch.cmp(&b.pitch)));
    }

    /// Akhir lagu dalam ketukan: `beat + dur` terbesar; 0 jika kosong.
    pub fn len_beats(&self) -> f64 {
        self.notes
            .iter()
            .map(|n| n.beat + n.dur)
            .fold(0.0, f64::max)
    }
}

/// Ringkasan lagu untuk daftar perpustakaan (dipakai server dan web).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongSummary {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub bpm: f64,
    pub keys: u8,
    pub notes: usize,
    pub has_audio: bool,
}

impl From<&Song> for SongSummary {
    fn from(s: &Song) -> Self {
        SongSummary {
            id: s.id.clone(),
            title: s.title.clone(),
            artist: s.artist.clone(),
            bpm: s.bpm,
            keys: s.keys,
            notes: s.notes.len(),
            has_audio: !s.audio.is_empty(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(beat: f64, dur: f64, pitch: u8) -> Note {
        Note {
            beat,
            dur,
            pitch,
            flags: NoteFlags::default(),
        }
    }

    #[test]
    fn json_roundtrip() {
        let mut s = Song::new("twinkle", "Twinkle", 100.0, 17);
        s.notes.push(note(0.0, 1.0, 60));
        s.notes.push(note(1.0, 1.0, 67));
        let back = Song::from_json(&s.to_json()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn rejects_future_format() {
        let mut s = Song::new("x", "X", 100.0, 17);
        s.format = 2;
        assert_eq!(
            Song::from_json(&s.to_json()),
            Err(SongError::UnsupportedFormat(2))
        );
    }

    #[test]
    fn rejects_bad_values() {
        let bad_bpm = Song::new("x", "X", 0.0, 17);
        assert_eq!(
            Song::from_json(&bad_bpm.to_json()),
            Err(SongError::BpmOutOfRange)
        );
        let bad_keys = Song::new("x", "X", 100.0, 12);
        assert_eq!(
            Song::from_json(&bad_keys.to_json()),
            Err(SongError::UnsupportedKeys)
        );
    }

    #[test]
    fn missing_flags_default() {
        let json = r#"{"format":1,"id":"x","title":"X","artist":"","bpm":100.0,
            "offset_sec":0.0,"keys":17,
            "notes":[{"beat":0.0,"dur":1.0,"pitch":60}],"audio":[]}"#;
        let s = Song::from_json(json).unwrap();
        assert_eq!(s.notes[0].flags, NoteFlags::default());
    }

    #[test]
    fn len_beats() {
        let mut s = Song::new("x", "X", 100.0, 17);
        assert_eq!(s.len_beats(), 0.0);
        s.notes.push(note(0.0, 1.0, 60));
        s.notes.push(note(3.0, 2.0, 62));
        assert_eq!(s.len_beats(), 5.0);
    }

    #[test]
    fn sorts_notes_on_load() {
        let mut s = Song::new("x", "X", 100.0, 17);
        s.notes.push(note(1.0, 1.0, 64));
        s.notes.push(note(0.0, 1.0, 67));
        s.notes.push(note(0.0, 1.0, 60));
        let back = Song::from_json(&s.to_json()).unwrap();
        let order: Vec<u8> = back.notes.iter().map(|n| n.pitch).collect();
        assert_eq!(order, vec![60, 67, 64]);
    }

    #[test]
    fn summary_from_song() {
        let mut s = Song::new("x", "X", 90.0, 10);
        s.notes.push(note(0.0, 1.0, 60));
        s.audio.push(AudioTrack {
            kind: AudioKind::Backing,
            file: "a.mp3".into(),
            semitones: 0,
        });
        let sum = SongSummary::from(&s);
        assert_eq!((sum.notes, sum.has_audio, sum.keys), (1, true, 10));
    }
}
