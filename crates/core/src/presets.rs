//! Lima lagu contoh bebas hak cipta, dibangun dari tab angka.

use crate::song::Song;
use crate::tab::parse_tab;

const PRESETS: [(&str, &str, f64, &str); 5] = [
    (
        "twinkle",
        "Twinkle Twinkle Little Star",
        100.0,
        "1 1 5 5 6 6 5:2 | 4 4 3 3 2 2 1:2 | 5 5 4 4 3 3 2:2 | 5 5 4 4 3 3 2:2 | 1 1 5 5 6 6 5:2 | 4 4 3 3 2 2 1:2",
    ),
    (
        "ode-to-joy",
        "Ode to Joy (Beethoven)",
        110.0,
        "3 3 4 5 | 5 4 3 2 | 1 1 2 3 | 3:1.5 2:0.5 2:2 | 3 3 4 5 | 5 4 3 2 | 1 1 2 3 | 2:1.5 1:0.5 1:2",
    ),
    (
        "happy-birthday",
        "Happy Birthday",
        100.0,
        "5:0.75 5:0.25 6 5 1° 7:2 | 5:0.75 5:0.25 6 5 2° 1°:2 | 5:0.75 5:0.25 5° 3° 1° 7 6:2 | 4°:0.75 4°:0.25 3° 1° 2° 1°:2",
    ),
    (
        "jingle-bells",
        "Jingle Bells (chorus)",
        130.0,
        "3 3 3:2 | 3 3 3:2 | 3 5 1:1.5 2:0.5 | 3:4 | 4 4 4:1.5 4:0.5 | 4 3 3 3:0.5 3:0.5 | 3 2 2 3 | 2:2 5:2 | 3 3 3:2 | 3 3 3:2 | 3 5 1:1.5 2:0.5 | 3:4 | 4 4 4:1.5 4:0.5 | 4 3 3 3:0.5 3:0.5 | 5 5 4 2 | 1:4",
    ),
    (
        "latihan-akor",
        "Chord practice",
        70.0,
        "(1 3 5):2 (4 6 1°):2 (5 7 2°):2 (1 3 5 1°):2 | (6 1° 3°):2 (4 6 1°):2 (5 7 2°):2 (1 3 5 1°):4",
    ),
];

/// Lagu contoh untuk mengisi perpustakaan kosong (17 bilah).
pub fn presets() -> Vec<Song> {
    PRESETS
        .iter()
        .map(|&(id, title, bpm, tab)| {
            let mut song = Song::new(id, title, bpm, 17);
            song.notes = parse_tab(tab, 17).notes;
            song
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_complete() {
        let ids: Vec<String> = presets().into_iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            [
                "twinkle",
                "ode-to-joy",
                "happy-birthday",
                "jingle-bells",
                "latihan-akor"
            ]
        );
        for &(id, _, _, tab) in &PRESETS {
            let p = parse_tab(tab, 17);
            assert_eq!(p.missing, 0, "{id} punya not yang hilang");
            assert!(!p.notes.is_empty(), "{id} kosong");
        }
        assert!(
            presets()
                .iter()
                .all(|s| s.keys == 17 && !s.notes.is_empty())
        );
    }
}
