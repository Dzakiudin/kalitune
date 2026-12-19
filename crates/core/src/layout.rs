//! Tata letak bilah kalimba (kunci C) untuk 17 dan 10 bilah.

/// Satu bilah: pitch MIDI (C4 = 60), digit notasi 1–7, dan jumlah titik oktaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tine {
    pub pitch: u8,
    pub digit: u8,
    pub dots: u8,
}

/// Jarak semitone digit 1–7 dari C.
const DIGIT_SEMITONES: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

const LAYOUT_17: &[Tine] = &[
    Tine {
        pitch: 86,
        digit: 2,
        dots: 2,
    }, // 2²
    Tine {
        pitch: 83,
        digit: 7,
        dots: 1,
    }, // 7¹
    Tine {
        pitch: 79,
        digit: 5,
        dots: 1,
    }, // 5¹
    Tine {
        pitch: 76,
        digit: 3,
        dots: 1,
    }, // 3¹
    Tine {
        pitch: 72,
        digit: 1,
        dots: 1,
    }, // 1¹
    Tine {
        pitch: 69,
        digit: 6,
        dots: 0,
    },
    Tine {
        pitch: 65,
        digit: 4,
        dots: 0,
    },
    Tine {
        pitch: 62,
        digit: 2,
        dots: 0,
    },
    Tine {
        pitch: 60,
        digit: 1,
        dots: 0,
    },
    Tine {
        pitch: 64,
        digit: 3,
        dots: 0,
    },
    Tine {
        pitch: 67,
        digit: 5,
        dots: 0,
    },
    Tine {
        pitch: 71,
        digit: 7,
        dots: 0,
    },
    Tine {
        pitch: 74,
        digit: 2,
        dots: 1,
    }, // 2¹
    Tine {
        pitch: 77,
        digit: 4,
        dots: 1,
    }, // 4¹
    Tine {
        pitch: 81,
        digit: 6,
        dots: 1,
    }, // 6¹
    Tine {
        pitch: 84,
        digit: 1,
        dots: 2,
    }, // 1²
    Tine {
        pitch: 88,
        digit: 3,
        dots: 2,
    }, // 3²
];

const LAYOUT_10: &[Tine] = &[
    Tine {
        pitch: 76,
        digit: 3,
        dots: 1,
    }, // 3¹
    Tine {
        pitch: 72,
        digit: 1,
        dots: 1,
    }, // 1¹
    Tine {
        pitch: 69,
        digit: 6,
        dots: 0,
    },
    Tine {
        pitch: 65,
        digit: 4,
        dots: 0,
    },
    Tine {
        pitch: 62,
        digit: 2,
        dots: 0,
    },
    Tine {
        pitch: 60,
        digit: 1,
        dots: 0,
    },
    Tine {
        pitch: 64,
        digit: 3,
        dots: 0,
    },
    Tine {
        pitch: 67,
        digit: 5,
        dots: 0,
    },
    Tine {
        pitch: 71,
        digit: 7,
        dots: 0,
    },
    Tine {
        pitch: 74,
        digit: 2,
        dots: 1,
    }, // 2¹
];

/// Tata letak bilah urutan kiri → kanan, atau `None` jika jumlah bilah tidak dikenal.
pub fn layout(keys: u8) -> Option<&'static [Tine]> {
    match keys {
        17 => Some(LAYOUT_17),
        10 => Some(LAYOUT_10),
        _ => None,
    }
}

/// Posisi (indeks kiri → kanan) pitch di tata letak `keys`.
pub fn tine_index(keys: u8, pitch: u8) -> Option<usize> {
    layout(keys)?.iter().position(|t| t.pitch == pitch)
}

/// Pitch MIDI dari digit 1–7 dan jumlah titik oktaf.
pub fn pitch_of(digit: u8, dots: u8) -> Option<u8> {
    if !(1..=7).contains(&digit) {
        return None;
    }
    let semis = DIGIT_SEMITONES[usize::from(digit - 1)];
    let pitch = 60 + u16::from(semis) + 12 * u16::from(dots);
    u8::try_from(pitch).ok()
}

/// Kebalikan dari [`pitch_of`]: `(digit, dots)`. `None` untuk not kromatis atau di bawah C4.
pub fn digit_dots(pitch: u8) -> Option<(u8, u8)> {
    if pitch < 60 {
        return None;
    }
    let offset = (pitch - 60) % 12;
    let digit = DIGIT_SEMITONES.iter().position(|&s| s == offset)? as u8 + 1;
    Some((digit, (pitch - 60) / 12))
}

/// Frekuensi Hz pitch MIDI dengan kalibrasi A4 = 440 Hz.
pub fn freq(pitch: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(pitch) - 69.0) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_17_has_17_tines_with_known_ends() {
        let tines = layout(17).expect("17 bilah harus ada");
        assert_eq!(tines.len(), 17);
        assert_eq!(tines[8].pitch, 60);
        assert_eq!(
            tines[0],
            Tine {
                pitch: 86,
                digit: 2,
                dots: 2
            }
        );
        assert_eq!(tines[16].pitch, 88);
    }

    #[test]
    fn layout_10_has_known_ends() {
        let tines = layout(10).expect("10 bilah harus ada");
        assert_eq!(tines.len(), 10);
        assert_eq!(tines[5].pitch, 60);
        assert_eq!(tines[0].pitch, 76);
    }

    #[test]
    fn every_tine_matches_its_digit_and_dots() {
        for keys in [17u8, 10] {
            for t in layout(keys).unwrap() {
                assert_eq!(pitch_of(t.digit, t.dots), Some(t.pitch), "{t:?}");
            }
        }
    }

    #[test]
    fn unknown_layout_is_none() {
        assert_eq!(layout(12), None);
    }

    #[test]
    fn tine_index_finds_pitch_or_none() {
        assert_eq!(tine_index(17, 79), Some(2));
        assert_eq!(tine_index(10, 79), None);
    }

    #[test]
    fn digit_dots_maps_chromatic_and_low_pitches() {
        assert_eq!(digit_dots(61), None);
        assert_eq!(digit_dots(72), Some((1, 1)));
        assert_eq!(digit_dots(59), None);
    }

    #[test]
    fn pitch_of_rejects_invalid_digits() {
        assert_eq!(pitch_of(0, 0), None);
        assert_eq!(pitch_of(8, 0), None);
        assert_eq!(pitch_of(1, 0), Some(60));
    }

    #[test]
    fn freq_matches_equal_temperament() {
        assert!((freq(69) - 440.0).abs() < 1e-9);
        assert!((freq(60) - 261.6256).abs() < 1e-3);
    }
}
