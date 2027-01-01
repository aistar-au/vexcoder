use super::*;

const ALWAYS: GoOn<'static> = &|| Ok(());

fn hits(text: &str, wanted: &str) -> Vec<(usize, String)> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, text).unwrap();
    let hits = Literal::new(wanted).unwrap().hits(&path, 100, ALWAYS);
    hits.unwrap()
        .into_iter()
        .map(|hit| (hit.line, hit.text))
        .collect()
}

fn one(line: usize, text: &str) -> Vec<(usize, String)> {
    vec![(line, text.to_string())]
}

#[test]
fn a_search_takes_its_text_as_it_is() {
    let text = "line one\nfn hello() {}\r\nlet a = [invalid;\n";
    assert_eq!(hits(text, "hello()"), one(2, "fn hello() {}"));
    assert_eq!(hits(text, "LINE"), []);
    assert_eq!(hits(text, "[invalid"), one(3, "let a = [invalid;"));
    assert_eq!(hits(text, "h.llo"), []);
    assert_eq!(hits(text, "line one\nfn"), []);
    assert_eq!(hits("a\0b hello", "hello"), []);
    assert_eq!(hits("eins\nÄRGER\nΟΔΟΣ", "ärger"), one(2, "ÄRGER"));
    assert_eq!(hits("eins\nÄRGER\nΟΔΟΣ", "οδος"), one(3, "ΟΔΟΣ"));
}

/// A plain search line by line gives the same, wherever the text lies between two pieces.
#[test]
fn a_match_between_two_pieces_is_found() {
    for (wanted, line) in [("needle", "a needle b needle"), ("nädel", "a NÄDEL b")] {
        for back in 0..=line.len() + 1 {
            let text = format!("{}\n{line}\nend", "x\n".repeat((PIECE - back) / 2));
            let number = 2 + (PIECE - back) / 2;
            assert_eq!(hits(&text, wanted), one(number, line), "{back}");
        }
    }
}

#[test]
fn a_match_late_in_a_giant_line_is_shown_with_its_place() {
    let before = 3 * PIECE + 11;
    let text = format!(
        "one\n{}needle{}\nlast needle",
        "é".repeat(before),
        "y".repeat(9_000)
    );
    let found = hits(&text, "needle");
    assert_eq!(found.len(), 2);
    assert_eq!(found[1], (3, "last needle".to_string()));
    let (line, shown) = &found[0];
    assert_eq!(*line, 2);
    assert!(shown.contains("éneedley"), "{shown}");
    assert!(shown.ends_with(" of a long line]"), "{shown}");
    assert!(shown.len() < MOST_SHOWN + 60);
    let numbers = shown.rsplit_once("[bytes ").unwrap().1;
    let (first, end) = numbers.split_once(' ').unwrap().0.split_once('-').unwrap();
    let line = text.lines().nth(1).unwrap();
    let part = &line[first.parse().unwrap()..end.parse().unwrap()];
    assert!(shown.starts_with(part));
}

#[test]
fn a_file_that_is_no_text_later_on_has_no_hits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.bin");
    let mut bytes = b"needle\n".repeat(PIECE);
    bytes.push(0xFF);
    std::fs::write(&path, bytes).unwrap();
    let literal = Literal::new("needle").unwrap();
    assert!(literal.hits(&path, usize::MAX, ALWAYS).is_err());
    assert!(size(&path).is_err());
}

#[test]
fn a_search_stops_between_two_pieces() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, vec![b'a'; 10 * PIECE]).unwrap();
    let asked = std::cell::Cell::new(0);
    let go_on = || {
        asked.set(asked.get() + 1);
        match asked.get() {
            3 => bail!("stopped"),
            _ => Ok(()),
        }
    };
    let literal = Literal::new("b").unwrap();
    assert!(literal.hits(&path, 1, &go_on).is_err());
    assert_eq!(asked.get(), 3);
}

#[test]
fn lines_and_sizes_are_counted_without_the_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    for text in ["", "a", "a\n", "a\nb", "\n\n", "é\nö\r\nü"] {
        std::fs::write(&path, text).unwrap();
        let lines = text.lines().count();
        assert_eq!(size(&path).unwrap(), (text.len() as u64, lines), "{text:?}");
        for (at, wanted) in text.lines().enumerate() {
            assert_eq!(line(&path, at + 1, ALWAYS).unwrap(), wanted);
        }
    }
    let long = format!("{}\nsecond\n{}", "a".repeat(2 * PIECE), "b".repeat(5_000));
    std::fs::write(&path, long).unwrap();
    assert_eq!(line(&path, 2, ALWAYS).unwrap(), "second");
    let third = line(&path, 3, ALWAYS).unwrap();
    assert!(
        third.ends_with("b [bytes 0-2000 of a long line]"),
        "{third}"
    );
}

/// The end of a long line that ends in CRLF.
#[test]
fn a_part_at_the_end_of_a_line_has_no_carriage_return() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, format!("{}needle\r\nnext\n", "x".repeat(9_000))).unwrap();
    let hits = Literal::new("needle").unwrap();
    let hits = hits.hits(&path, 9, &|| Ok(())).unwrap();
    assert!(!hits[0].text.contains('\r'), "{:?}", hits[0].text);
    assert!(
        hits[0].text.contains("needle [bytes "),
        "{:?}",
        hits[0].text
    );
}

#[test]
fn there_is_more_only_when_there_is_more() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "needle\n".repeat(3)).unwrap();
    let literal = Literal::new("needle").unwrap();
    for (most, count, more) in [(2, 2, true), (3, 3, false), (4, 3, false)] {
        let found = literal.hits_within(&path, (most, usize::MAX), ALWAYS);
        let (hits, cut) = found.unwrap();
        assert_eq!((hits.len(), cut), (count, more), "{most}");
    }
}

#[test]
fn a_carriage_return_inside_a_long_line_stays() {
    for at in 0..1_010 {
        let text = format!(
            "{}needle{}\r{}\n",
            "x".repeat(9_000),
            "y".repeat(at),
            "z".repeat(2_000)
        );
        let hit = &hits(&text, "needle")[0].1;
        let (shown, place) = hit.rsplit_once(" [bytes ").unwrap();
        let (from, to) = place.split_once('-').unwrap();
        let to = to.split(' ').next().unwrap();
        let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse().unwrap());
        assert_eq!(shown.as_bytes(), &text.as_bytes()[from..to], "at {at}");
    }
}
