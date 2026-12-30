//! Where to read on in a result that was given only in part: `tx_<32 hex digits>:<offset>`. The
//! offset counts bytes from the start of that result, so nine digits are enough at any place of a
//! long file.
use std::fmt;
use xxhash_rust::xxh3::xxh3_128;

const MOST_DIGITS: usize = 9;
pub(crate) const MOST: usize = 999_999_999;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cursor {
    pub(crate) id: String,
    pub(crate) at: usize,
}

pub(crate) fn is_id(text: &str) -> bool {
    let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
    text.strip_prefix("tx_")
        .is_some_and(|digits| digits.len() == 32 && digits.bytes().all(hex))
}

/// The name of the result of this call in a cursor.
pub(crate) fn id_of(call: &str) -> String {
    match is_id(call) {
        true => call.into(),
        false => format!("tx_{:032x}", xxh3_128(call.as_bytes())),
    }
}

impl Cursor {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (id, at) = text.split_once(':')?;
        let digits =
            (1..=MOST_DIGITS).contains(&at.len()) && at.bytes().all(|b| b.is_ascii_digit());
        if !is_id(id) || !digits || at.starts_with('0') {
            return None;
        }
        Some(Self {
            id: id.into(),
            at: at.parse().ok()?,
        })
    }
}

impl fmt::Display for Cursor {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}:{}", self.id, self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_written_as_a_cursor_is_one() {
        let id = "tx_0123456789abcdef0123456789abcdef";
        let cursor = Cursor::parse(&format!("{id}:192")).unwrap();
        assert_eq!((cursor.id.as_str(), cursor.at), (id, 192));
        assert_eq!(cursor.to_string(), format!("{id}:192"));
        let upper = id.to_uppercase();
        for wrong in ["", id, "192", "tx_12:1", &upper] {
            assert_eq!(Cursor::parse(wrong), None, "{wrong}");
        }
        for at in ["", "0", "01", "-1", "+1", " 1", "1.0", "1234567890", "1:2"] {
            assert_eq!(Cursor::parse(&format!("{id}:{at}")), None, "{at}");
        }
        assert_eq!(id_of(id), id);
        assert!(is_id(&id_of("call_1")) && id_of("call_1") != id_of("call_2"));
    }
}
