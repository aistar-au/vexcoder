//! Files whose letters and line ends are right where one piece ends and the next begins.
use super::tests::{ID, payload, whole};
use super::*;

/// Letters and line ends of several bytes at every place around the end of a piece, in a real file.
#[test]
fn a_piece_can_end_inside_a_letter_or_a_line_end() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.rs");
    let files = crate::tools::ToolOperator::new(dir.path().to_path_buf());
    for unit in ["🦀", "é", "\r\n", "\r\n\r\n", "e\u{301}\r\n"] {
        for before in PIECE - unit.len()..=PIECE {
            let source = format!("{}{unit}tail\r\n🦀 last", "x".repeat(before));
            std::fs::write(&path, &source).unwrap();
            let (mut start, mut got) = (whole(), String::new());
            loop {
                let page = files.read_page("a.rs", &start, 30_000).unwrap();
                let shown = page.shown(ID, 30_000, false).unwrap();
                got.push_str(payload(&shown.text));
                start = match shown.next {
                    Next::End => break,
                    Next::Line(first) => Start::Line {
                        first,
                        most: usize::MAX,
                    },
                    Next::Inside => page.after(shown.end).unwrap(),
                };
            }
            assert!(got == source, "{unit:?} after {before} bytes");
            // A cursor right at the end of the piece, or where the letter before it ends.
            let page = files.read_page("a.rs", &whole(), 90_000).unwrap();
            if let Some(start) = page.after(before + unit.len()) {
                let page = files.read_page("a.rs", &start, 2_000).unwrap();
                assert!(source[before + unit.len()..].starts_with(&page.text));
            }
            let last = source.lines().count();
            let start = Start::Line {
                first: last,
                most: 1,
            };
            let page = files.read_page("a.rs", &start, 2_000).unwrap();
            assert_eq!((page.text.as_str(), page.total), ("🦀 last", last));
        }
    }
}
