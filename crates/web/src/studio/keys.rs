//! Pemetaan tombol keyboard editor Studio (murni, diuji di host).

/// Aksi keyboard yang dikenali oleh editor not Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum EdKey {
    Undo,
    Redo,
    Delete,
    SelectAll,
    OctaveUp,
    OctaveDown,
    Left,
    Right,
    Up,
    Down,
    PlayPause,
    Save,
}

/// Peta kombinasi tombol `(key, ctrl, shift)` ke aksi editor.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn editor_key(key: &str, ctrl: bool, shift: bool) -> Option<EdKey> {
    if ctrl {
        return match (key, shift) {
            ("z" | "Z", false) => Some(EdKey::Undo),
            ("z" | "Z", true) | ("y" | "Y", false) => Some(EdKey::Redo),
            ("a" | "A", false) => Some(EdKey::SelectAll),
            ("s" | "S", false) => Some(EdKey::Save),
            _ => None,
        };
    }
    match (key, shift) {
        ("Delete" | "Backspace", _) => Some(EdKey::Delete),
        ("ArrowUp", true) => Some(EdKey::OctaveUp),
        ("ArrowDown", true) => Some(EdKey::OctaveDown),
        ("ArrowUp", false) => Some(EdKey::Up),
        ("ArrowDown", false) => Some(EdKey::Down),
        ("ArrowLeft", false) => Some(EdKey::Left),
        ("ArrowRight", false) => Some(EdKey::Right),
        (" ", false) => Some(EdKey::PlayPause),
        _ => None,
    }
}

/// Event keyboard yang berasal dari kolom teks/pilihan tidak boleh memicu pintasan editor.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn ignores_editor_key_target(tag: &str) -> bool {
    matches!(
        tag.to_ascii_uppercase().as_str(),
        "INPUT" | "TEXTAREA" | "SELECT"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo() {
        assert_eq!(editor_key("z", true, false), Some(EdKey::Undo));
        assert_eq!(editor_key("Z", true, false), Some(EdKey::Undo));
        assert_eq!(editor_key("y", true, false), Some(EdKey::Redo));
        assert_eq!(editor_key("Y", true, false), Some(EdKey::Redo));
        assert_eq!(editor_key("z", true, true), Some(EdKey::Redo));
        assert_eq!(editor_key("Z", true, true), Some(EdKey::Redo));
        assert_eq!(editor_key("z", false, false), None);
    }

    #[test]
    fn delete_and_select_all() {
        assert_eq!(editor_key("Delete", false, false), Some(EdKey::Delete));
        assert_eq!(editor_key("Backspace", false, false), Some(EdKey::Delete));
        assert_eq!(editor_key("a", true, false), Some(EdKey::SelectAll));
        assert_eq!(editor_key("A", true, false), Some(EdKey::SelectAll));
        assert_eq!(editor_key("a", false, false), None);
    }

    #[test]
    fn arrows_and_octave() {
        assert_eq!(editor_key("ArrowUp", false, true), Some(EdKey::OctaveUp));
        assert_eq!(
            editor_key("ArrowDown", false, true),
            Some(EdKey::OctaveDown)
        );
        assert_eq!(editor_key("ArrowUp", false, false), Some(EdKey::Up));
        assert_eq!(editor_key("ArrowDown", false, false), Some(EdKey::Down));
        assert_eq!(editor_key("ArrowLeft", false, false), Some(EdKey::Left));
        assert_eq!(editor_key("ArrowRight", false, false), Some(EdKey::Right));
        assert_eq!(editor_key("ArrowUp", true, false), None);
    }

    #[test]
    fn space_and_save() {
        assert_eq!(editor_key(" ", false, false), Some(EdKey::PlayPause));
        assert_eq!(editor_key("s", true, false), Some(EdKey::Save));
        assert_eq!(editor_key("S", true, false), Some(EdKey::Save));
        assert_eq!(editor_key("s", false, false), None);
    }

    #[test]
    fn ignores_form_inputs() {
        assert!(ignores_editor_key_target("input"));
        assert!(ignores_editor_key_target("INPUT"));
        assert!(ignores_editor_key_target("TEXTAREA"));
        assert!(ignores_editor_key_target("select"));
        assert!(!ignores_editor_key_target("CANVAS"));
        assert!(!ignores_editor_key_target("BODY"));
        assert!(!ignores_editor_key_target("DIV"));
    }
}
