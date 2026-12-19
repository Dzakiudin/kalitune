//! Tab angka kalimba: parse dan ekspor.

use crate::layout::{digit_dots, layout, pitch_of};
use crate::song::{Note, NoteFlags};

#[derive(Debug, Clone, PartialEq)]
pub struct TabParse {
    pub notes: Vec<Note>,
    pub len_beats: f64,
    pub missing: usize,
}

const EPS: f64 = 1e-9;

fn is_dot(c: char) -> bool {
    matches!(c, '\u{b0}' | '\'' | '*')
}

/// Ambil satu token dari `chars[i..]`: `(...)` (opsional diikuti `:dur`) atau deretan non-spasi tanpa `|`.
/// `last_close` = indeks `)` terakhir di `chars` (dihitung sekali, supaya pemindaian tetap linear).
fn next_token(chars: &[char], mut i: usize, last_close: Option<usize>) -> (String, usize) {
    let start = i;
    if chars[i] == '(' && last_close.is_some_and(|c| c >= i) {
        while i < chars.len() && chars[i] != ')' {
            i += 1;
        }
        if i < chars.len() {
            i += 1; // ')'
        }
        if i < chars.len() && chars[i] == ':' {
            while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '|' {
                i += 1;
            }
        }
    } else {
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '|' {
            i += 1;
        }
    }
    (chars[start..i].iter().collect(), i)
}

fn parse_dur(s: &str) -> f64 {
    match s.trim().parse::<f64>() {
        Ok(d) if d.is_finite() && d > 0.0 => d,
        _ => 1.0,
    }
}

/// Pisah `body:dur`. Untuk akor, `:` dicari setelah `)` terakhir.
fn split_body_dur(token: &str) -> (&str, f64) {
    let from = token.rfind(')').map_or(0, |p| p + 1);
    match token[from..].find(':') {
        Some(off) => {
            let at = from + off;
            (&token[..at], parse_dur(&token[at + 1..]))
        }
        None => (token, 1.0),
    }
}

/// Baca not `[1-7][°'*]*` dari `body`; kembalikan daftar `(digit, titik)`.
fn scan_notes(body: &str) -> Vec<(u8, u8)> {
    let mut out = Vec::new();
    let mut it = body.chars().peekable();
    while let Some(c) = it.next() {
        if let Some(d) = c.to_digit(10).filter(|d| (1..=7).contains(d)) {
            let mut dots: u8 = 0;
            while it.peek().is_some_and(|&n| is_dot(n)) {
                it.next();
                dots = dots.saturating_add(1);
            }
            out.push((d as u8, dots));
        }
    }
    out
}

pub fn parse_tab(src: &str, keys: u8) -> TabParse {
    let tines = layout(keys);
    let chars: Vec<char> = src.chars().collect();
    let last_close = chars.iter().rposition(|&c| c == ')');
    let mut notes = Vec::new();
    let mut missing = 0usize;
    let mut t = 0.0f64;
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i].is_whitespace() || chars[i] == '|' {
            i += 1;
            continue;
        }
        let (token, next) = next_token(&chars, i, last_close);
        i = next;
        let (body, dur) = split_body_dur(&token);
        if !body.is_empty() && body.chars().all(|c| c == '-') {
            t += body.chars().count() as f64 * dur;
            continue;
        }
        for (digit, dots) in scan_notes(body) {
            let pitch = pitch_of(digit, dots)
                .filter(|p| tines.is_some_and(|l| l.iter().any(|x| x.pitch == *p)));
            match pitch {
                Some(pitch) => notes.push(Note {
                    beat: t,
                    dur,
                    pitch,
                    flags: NoteFlags::default(),
                }),
                None => missing += 1,
            }
        }
        t += dur;
    }
    notes.sort_by(|a, b| a.beat.total_cmp(&b.beat).then(a.pitch.cmp(&b.pitch)));
    TabParse {
        notes,
        len_beats: t,
        missing,
    }
}

fn fmt_num(x: f64) -> String {
    format!("{}", (x * 1e9).round() / 1e9)
}

/// Jeda lebih panjang dari ini ditulis sebagai satu token `-:<n>`.
const MAX_DASH_REST: f64 = 8.0;

fn push_rests(out: &mut Vec<String>, gap: f64) {
    if gap > MAX_DASH_REST {
        out.push(format!("-:{}", fmt_num(gap)));
        return;
    }
    let whole = (gap + EPS).floor();
    for _ in 0..whole as usize {
        out.push("-".to_string());
    }
    let rest = gap - whole;
    if rest > EPS {
        out.push(format!("-:{}", fmt_num(rest)));
    }
}

fn note_text(pitch: u8) -> Option<String> {
    let (digit, dots) = digit_dots(pitch)?;
    let mut s = digit.to_string();
    s.extend(std::iter::repeat_n('\u{b0}', usize::from(dots)));
    Some(s)
}

pub fn to_tab(notes: &[Note]) -> (String, usize) {
    let mut skipped = 0usize;
    let mut writable: Vec<(Note, String)> = Vec::new();
    for n in notes {
        match note_text(n.pitch) {
            Some(text) => writable.push((*n, text)),
            None => skipped += 1,
        }
    }
    writable.sort_by(|a, b| {
        a.0.beat
            .total_cmp(&b.0.beat)
            .then(a.0.pitch.cmp(&b.0.pitch))
    });

    // Kelompokkan not dengan beat yang sama.
    let mut groups: Vec<(f64, f64, Vec<String>)> = Vec::new(); // (beat, dur, teks)
    for (n, text) in writable {
        match groups.last_mut() {
            Some(g) if (g.0 - n.beat).abs() < EPS => {
                g.1 = g.1.max(n.dur);
                g.2.push(text);
            }
            _ => groups.push((n.beat, n.dur, vec![text])),
        }
    }

    let mut out: Vec<String> = Vec::new();
    let mut cursor = 0.0f64;
    for (idx, (beat, dur, texts)) in groups.iter().enumerate() {
        let gap = beat - cursor;
        if gap > EPS {
            push_rests(&mut out, gap);
        }
        let mut d = if *dur > EPS { *dur } else { 1.0 };
        if let Some(next) = groups.get(idx + 1) {
            d = d.min(next.0 - beat);
        }
        let body = if texts.len() == 1 {
            texts[0].clone()
        } else {
            format!("({})", texts.join(" "))
        };
        if (d - 1.0).abs() < EPS {
            out.push(body);
        } else {
            out.push(format!("{body}:{}", fmt_num(d)));
        }
        cursor = beat + d;
    }
    (out.join(" "), skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_unclosed_parens_is_fast() {
        let src = "( ".repeat(1_000_000);
        let start = std::time::Instant::now();
        let _ = parse_tab(&src, 17);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
    }

    fn pitches(p: &TabParse) -> Vec<u8> {
        p.notes.iter().map(|n| n.pitch).collect()
    }
    fn beats(p: &TabParse) -> Vec<f64> {
        p.notes.iter().map(|n| n.beat).collect()
    }

    #[test]
    fn twinkle() {
        let p = parse_tab("1 1 5 5 6 6 5:2", 17);
        assert_eq!(pitches(&p), vec![60, 60, 67, 67, 69, 69, 67]);
        assert_eq!(beats(&p), vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(p.notes.last().unwrap().dur, 2.0);
        assert_eq!(p.len_beats, 8.0);
        assert_eq!(p.missing, 0);
    }

    #[test]
    fn chord_rest_octave() {
        let p = parse_tab("(1 3 5):2 - 1°", 17);
        assert_eq!(pitches(&p), vec![60, 64, 67, 72]);
        assert_eq!(beats(&p), vec![0.0, 0.0, 0.0, 3.0]);
        assert!(p.notes[..3].iter().all(|n| n.dur == 2.0));
        assert_eq!(p.len_beats, 4.0);
    }

    #[test]
    fn zero_rest_two_dots() {
        let p = parse_tab("0 1''", 17);
        assert_eq!(pitches(&p), vec![84]);
        assert_eq!(beats(&p), vec![1.0]);
    }

    #[test]
    fn bars_ignored() {
        assert_eq!(parse_tab("1 | 2", 17), parse_tab("1 2", 17));
    }

    #[test]
    fn missing_on_ten() {
        let p = parse_tab("5° 1", 10);
        assert_eq!(p.missing, 1);
        assert_eq!(pitches(&p), vec![60]);
        assert_eq!(beats(&p), vec![1.0]);
    }

    #[test]
    fn garbage_no_panic() {
        let p = parse_tab("abc :: ((( 9 ):x", 17);
        assert!(p.notes.is_empty());
        assert_eq!(p.missing, 0);
        assert_eq!(p.len_beats, 3.0);
    }

    #[test]
    fn unclosed_paren_does_not_collapse() {
        let p = parse_tab("(1 3 5 2", 17);
        assert_eq!(pitches(&p), vec![60, 64, 67, 62]);
        assert_eq!(beats(&p), vec![0.0, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn export_float_noise_is_clean() {
        let mk = |beat| Note {
            beat,
            dur: 0.4,
            pitch: 60,
            flags: NoteFlags::default(),
        };
        let (s, _) = to_tab(&[mk(0.0), mk(0.7), mk(1.1)]);
        assert_eq!(s, "1:0.4 -:0.3 1:0.4 1:0.4");
    }

    #[test]
    fn export_nonpositive_dur_is_one() {
        let n = Note {
            beat: 0.0,
            dur: 0.0,
            pitch: 60,
            flags: NoteFlags::default(),
        };
        assert_eq!(to_tab(&[n]).0, "1");
    }

    #[test]
    fn unknown_layout_all_missing() {
        let p = parse_tab("1 2", 12);
        assert!(p.notes.is_empty());
        assert_eq!(p.missing, 2);
    }

    #[test]
    fn roundtrip() {
        let p = parse_tab("1 (1 3) - 5:2", 17);
        assert_eq!(to_tab(&p.notes).0, "1 (1 3) - 5:2");
    }

    #[test]
    fn export_chromatic() {
        let n = Note {
            beat: 0.0,
            dur: 1.0,
            pitch: 61,
            flags: NoteFlags::default(),
        };
        assert_eq!(to_tab(&[n]).1, 1);
    }

    #[test]
    fn export_fractional_gap_and_dots() {
        let p = parse_tab("1:0.5 -:1.5 2°", 17);
        assert_eq!(to_tab(&p.notes).0, "1:0.5 - -:0.5 2°");
    }
}
