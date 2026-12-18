//! Row ids. The web uses TEXT ids (mostly cuid); the desktop creates UUIDv7
//! strings, which fit the same columns and sort by creation time.

/// A new UUIDv7 id as a lowercase hyphenated string.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_v7_and_unique() {
        let a = new_id();
        let b = new_id();
        assert_ne!(a, b);
        let parsed = uuid::Uuid::parse_str(&a).expect("valid uuid");
        assert_eq!(parsed.get_version_num(), 7);
        assert_eq!(a.len(), 36);
    }
}
