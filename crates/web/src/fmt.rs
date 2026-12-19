//! Helper murni untuk teks antarmuka (bisa diuji di host).

/// "17 bilah" / "10 bilah".
pub fn bilah_label(keys: u8) -> String {
    format!("{keys} bilah")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_bilah() {
        assert_eq!(bilah_label(17), "17 bilah");
        assert_eq!(bilah_label(10), "10 bilah");
    }
}
