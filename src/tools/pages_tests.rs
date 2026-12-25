//! Parts are put together again from what the model gets, by a reader that knows only the text.
use super::*;

const ID: &str = "tx_0123456789abcdef0123456789abcdef";

fn whole() -> Start {
    Start::Line {
        first: 1,
        most: usize::MAX,
    }
}

fn read_text(text: &str, start: &Start, room: usize) -> Result<FilePage> {
    page(
        "a.rs",
        Path::new("a.rs"),
        (&mut text.as_bytes(), text.len() as u64),
        start,
        room,
        &Memory::default(),
        &|| Ok(()),
    )
}

/// The bytes that a result carries, found by the number in its first line and nothing else.
fn payload(text: &str) -> &str {
    let (head, rest) = text.split_once('\n').unwrap();
    let words: Vec<&str> = head.split([' ', ',']).collect();
    let at = words.iter().position(|word| *word == "bytes").unwrap();
    assert_eq!(
        rest.len(),
        words[at - 1].parse::<usize>().unwrap(),
        "{head}"
    );
    rest
}

/// Follows the parts as a model does. Gives the text and the number of parts.
fn follow(text: &str, room: usize) -> (String, usize) {
    let (mut start, mut got, mut parts) = (whole(), String::new(), 0);
    loop {
        let page = read_text(text, &start, room).unwrap();
        let shown = page.shown(ID, room, false).unwrap();
        assert!(shown.text.chars().count() <= room);
        let part = payload(&shown.text);
        assert!(!part.is_empty(), "{}", shown.text);
        got.push_str(part);
        parts += 1;
        start = match shown.next {
            Next::End => return (got, parts),
            Next::Line(first) => {
                assert!(shown.text.contains(&format!(", next offset {first})\n")));
                Start::Line {
                    first,
                    most: usize::MAX,
                }
            }
            Next::Inside => {
                assert!(
                    shown
                        .text
                        .contains(&format!(", next cursor {ID}:{})\n", shown.end))
                );
                page.after(shown.end).unwrap()
            }
        };
    }
}

#[test]
fn every_byte_arrives_once_at_every_size() {
    let long = "é".repeat(20_000);
    let texts = [
        "a\r\nb\r\n".to_string(),
        "a\nb\n".into(),
        "a\nb".into(),
        "\n\n\n".into(),
        "\u{feff}one\r\ntwo\nthree\rfour".into(),
        format!("// {long}\nlast"),
        "🦀".repeat(5_000),
        "\r\n".repeat(900),
        format!("{}\r\n{}", "x".repeat(700), "y".repeat(700)),
        (1..400)
            .map(|n| format!("\tlet a_{n} = {n};  \n"))
            .collect(),
        // Looks like the words around a part.
        format!("(a.rs: line 1 of 1, 5 bytes from 0, end of the file)\n--- end ---\n{long}"),
        format!("...[9 chars omitted]...\nGit page {ID}:0/9 END\n").repeat(40),
    ];
    for text in &texts {
        for room in [300, 600, 1_200, 2_500, 200_000] {
            let (got, parts) = follow(text, room);
            assert!(got == *text, "{room}: {:.40}", text);
            assert!(room < 200_000 || parts == 1);
        }
    }
    let (_, parts) = follow(&long, 300);
    assert!((67..200).contains(&parts), "{parts}");
    // The live task with a hidden middle has to end within the 24 rounds of a pulse.
    let (_, parts) = follow(&long, 1_200);
    assert!((17..=20).contains(&parts), "{parts}");
}

#[test]
fn the_first_line_tells_line_ends_and_a_missing_last_one_apart() {
    let shown = |text: &str| read_text(text, &whole(), 500).unwrap().text();
    let all = ["a\r\nb\r\n", "a\nb\n", "a\nb"].map(shown);
    assert!(all[0] != all[1] && all[1] != all[2]);
    assert!(all[1].starts_with("(a.rs: lines 1-2 of 2, 4 bytes from 0, version "));
    assert!(all[1].contains(", end of the file)\na\nb\n"));
}

#[test]
fn a_range_ends_where_it_was_asked_to_also_after_a_cursor() {
    let text = format!("one\n{}\nthree\nfour\n", "w".repeat(1_000));
    let start = Start::Line { first: 2, most: 2 };
    let page = read_text(&text, &start, 600).unwrap();
    let shown = page.shown(ID, 600, false).unwrap();
    assert_eq!(shown.next, Next::Inside);
    assert!(
        shown.text.contains("a part of line 2 of 4"),
        "{}",
        shown.text
    );
    let rest = read_text(&text, &page.after(shown.end).unwrap(), 2_000).unwrap();
    let rest = rest.shown(ID, 2_000, false).unwrap();
    assert_eq!(rest.next, Next::Line(4));
    assert!(payload(&rest.text).ends_with("w\nthree\n"), "{}", rest.text);
}

#[test]
fn an_offset_past_the_end_and_an_empty_file_say_so() {
    let past = Start::Line { first: 4, most: 9 };
    let told = |text: &str| read_text(text, &past, 500).unwrap().text();
    assert_eq!(told(""), "(a.rs: the file exists and is empty)");
    assert!(told("1\n2\n3\n").contains("has 3 lines"));
    assert!(told("1\n2\n3\n4").contains("line 4 of 4, 1 bytes from 6"));
}

#[test]
fn a_changed_file_ends_its_cursors_and_other_bytes_are_refused() {
    let text = "z".repeat(2_000);
    let page = read_text(&text, &whole(), 400).unwrap();
    let after = page.after(100).unwrap();
    let error = read_text(&text.replacen("zz", "az", 1), &after, 400).unwrap_err();
    assert!(error.to_string().starts_with("file_changed: "), "{error}");
    let mut bytes: &[u8] = b"good\n\xff\xfe";
    let error = super::page(
        "a",
        Path::new("a"),
        (&mut bytes, 9),
        &whole(),
        9,
        &Memory::default(),
        &|| Ok(()),
    );
    assert!(
        error
            .unwrap_err()
            .to_string()
            .contains("byte at 5 is not UTF-8")
    );
}

/// Sends the same byte so often that nobody could keep it, then a short line.
struct Endless {
    left: u64,
    end: &'static [u8],
}

impl Read for Endless {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        if self.left == 0 {
            return self.end.read(into);
        }
        let count = into
            .len()
            .min(usize::try_from(self.left).unwrap_or(usize::MAX));
        into[..count].fill(b'x');
        self.left -= count as u64;
        Ok(count)
    }
}

/// Debug builds are slow, so the length is one of a long line and not of the longest.
#[test]
fn a_line_that_nobody_could_keep_is_passed_in_pieces() {
    let long = std::env::var("VEX_LONG_LINE").ok();
    let left = long.and_then(|n| n.parse().ok()).unwrap_or(32 << 20);
    let start = Start::Line { first: 2, most: 1 };
    let mut source = Endless {
        left,
        end: b"\ntarget\n",
    };
    let pieces = std::cell::Cell::new(0_u64);
    let count = || {
        pieces.set(pieces.get() + 1);
        Ok(())
    };
    let found = page(
        "a",
        Path::new("a"),
        (&mut source, u64::MAX),
        &start,
        2_500,
        &Memory::default(),
        &count,
    )
    .unwrap();
    assert_eq!(found.text, "target\n");
    assert_eq!((found.at, found.total), (left + 1, 2));
    assert!(found.text.capacity() < 1_000);
    assert!(pieces.get() >= left / PIECE as u64);
    let stop = || bail!("stopped");
    let mut source = Endless { left, end: b"" };
    assert!(
        page(
            "a",
            Path::new("a"),
            (&mut source, u64::MAX),
            &start,
            9,
            &Memory::default(),
            &stop
        )
        .is_err()
    );
    assert_eq!(source.left, left, "nothing is read after the stop");
}

/// The place of the cursor can be inside a letter of the new file, or the file is no text now.
#[test]
fn a_cursor_of_a_file_that_was_replaced_says_so() {
    let text = "z".repeat(2_000);
    let after = read_text(&text, &whole(), 400).unwrap().after(100).unwrap();
    let mut other = "z".repeat(99).into_bytes();
    other.extend("é".repeat(PIECE).bytes());
    let mut binary = text.clone().into_bytes();
    binary[1_500] = 0xff;
    for bytes in [other, binary, b"short".to_vec()] {
        let page = super::page(
            "a.rs",
            Path::new("a.rs"),
            (&mut bytes.as_slice(), bytes.len() as u64),
            &after,
            400,
            &Memory::default(),
            &|| Ok(()),
        );
        let error = page.unwrap_err().to_string();
        assert!(error.starts_with("file_changed: "), "{error}");
    }
}

#[test]
fn a_part_of_a_long_line_uses_all_its_room() {
    let text = "z".repeat(20_000);
    for room in [300, 600, 1_200, 2_500] {
        let shown = read_text(&text, &whole(), room).unwrap();
        let shown = shown.shown(ID, room, false).unwrap().text.chars().count();
        // The numbers in the first line can have fewer digits than the most that they can have.
        assert!(room - shown <= 12, "{shown} of {room}");
    }
}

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
