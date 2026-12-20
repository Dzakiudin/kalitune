//! Helper murni untuk teks antarmuka (bisa diuji di host).

use crate::i18n::{Fmt, Lang};

/// "17 keys" / "17 bilah".
pub fn bilah_label(lang: Lang, keys: u8) -> String {
    lang.fmt(Fmt::Keys(keys))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_bilah() {
        assert_eq!(bilah_label(Lang::Id, 17), "17 bilah");
        assert_eq!(bilah_label(Lang::Id, 10), "10 bilah");
        assert_eq!(bilah_label(Lang::En, 17), "17 keys");
        assert_eq!(bilah_label(Lang::En, 10), "10 keys");
    }
}
