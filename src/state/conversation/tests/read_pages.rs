//! What the model sees of a file after the prompt had no room for all of it.
use super::reading::*;
use super::*;

#[test]
fn a_part_that_is_shortened_keeps_whole_lines_and_moves_the_next_offset_back() {
    let line = |n: usize| match n % 7 {
        0 => format!("\tlet sentinel_{n} = \"...[9 chars omitted]...\";"),
        1 => String::new(),
        _ => format!("let sentinel_{n} = {};", "ä".repeat(n % 11)),
    };
    let source: Vec<String> = (1..=1_600).map(line).collect();
    let folder = "long_folder_name/".repeat(9);
    for (name, end) in [
        ("a.rs".to_string(), "\n"),
        (format!("{folder}a.rs"), "\r\n"),
    ] {
        let mut reader = Reader::new(&name, &source.join(end));
        for chars in [1_200, 600, 300] {
            let id = reader.read(101, 80);
            let text = reader.seen(&id);
            let whole = payload(&text);
            assert_eq!(whole, source[100..180].join(end) + end);
            reader.manager.shorten_new_results(0, chars);
            let text = reader.seen(&id);
            assert!(text.chars().count() <= chars, "{chars}: {text}");
            let shown = payload(&text);
            assert!(!shown.is_empty() && shown.len() < whole.len(), "{text}");
            assert!(whole.starts_with(shown) && shown.ends_with(end), "{text}");
            let last = 100 + shown.lines().count();
            assert_eq!(next_offset(&text), Some(last + 1), "{chars}: {text}");
            assert!(
                text.contains(&format!("lines 101-{last} of 1600, ")),
                "{text}"
            );
        }
    }
}

/// Follows a file through the admission with this many words in front of each request.
fn follow(source: &str, words: usize, native: bool) -> usize {
    let mut reader = Reader::new("a.rs", source);
    let mut input = json!({ "path": "a.rs" });
    let mut got = String::new();
    for calls in 1.. {
        reader.manager.api_messages.clear();
        reader.ask(words);
        let id = format!("call_{calls}");
        reader.call_as(&id, input, native, 6_000).unwrap();
        reader.manager.admit_request(0, 0).unwrap();
        let text = match &reader.manager.api_messages.last().unwrap().content {
            Content::Text(text) => {
                let text = text.strip_prefix("tool_result read_file:\n");
                text.unwrap().to_string()
            }
            Content::Blocks(_) => reader.seen(&id),
        };
        reader.answered();
        assert!(!payload(&text).is_empty(), "{text}");
        got.push_str(payload(&text));
        input = match (next_offset(&text), next_cursor(&text)) {
            (Some(offset), None) => json!({ "path": "a.rs", "offset": offset }),
            (None, Some(cursor)) => json!({ "cursor": cursor }),
            _ => {
                assert!(text.contains(", end of the file)\n"), "{text}");
                assert!(got == source, "{words} {native}: other bytes");
                return calls;
            }
        };
    }
    unreachable!()
}

#[test]
fn shortened_parts_lead_to_every_byte_through_the_admission() {
    let lines: String = (1..=90)
        .map(|n| format!("let sentinel_{n} = {n};\r\n"))
        .collect();
    let long = format!("{}\t🦀\r\n\nlast \n--- end ---", "é".repeat(9_000));
    for source in [lines, long] {
        for native in [true, false] {
            // Room for the whole part, then only for 1,200, 600 and 300 characters of it.
            let calls = [100, 3_700, 3_900].map(|words| follow(&source, words, native));
            assert!(calls[0] < calls[2], "{calls:?}");
        }
    }
}

#[test]
fn a_line_that_does_not_fit_is_called_a_part_of_a_line() {
    let mut reader = Reader::new("wide.rs", &format!("// {}\nlast", "é".repeat(20_000)));
    let id = reader.read(1, 2);
    let mut last = usize::MAX;
    for chars in [6_000, 1_200, 600, 300] {
        reader.manager.shorten_new_results(0, chars);
        let text = reader.seen(&id);
        assert!(text.chars().count() <= chars, "{text}");
        assert!(text.contains("a part of line 1 of 2, "), "{text}");
        assert_eq!(next_offset(&text), None, "{text}");
        let (_, at) = next_cursor(&text)
            .unwrap()
            .split_once(':')
            .map(|(a, b)| (a.len(), b.parse::<usize>().unwrap()))
            .unwrap();
        assert_eq!(at, payload(&text).len());
        assert!(at < last && !text.contains("omitted"), "{text}");
        last = at;
    }
}

#[test]
fn a_part_that_is_still_in_the_prompt_is_not_sent_again() {
    let mut reader = Reader::new("a.txt", "one\ntwo\nthree\nfour");
    let start = json!({ "path": "a.txt", "limit": 2 });
    let end = json!({ "path": "a.txt", "offset": 3 });
    let told = |reader: &mut Reader, input: &serde_json::Value| {
        let id = reader.call(input.clone()).unwrap();
        reader.answered();
        reader.seen(&id)
    };
    assert!(told(&mut reader, &start).contains("lines 1-2 of 4, 8 bytes from 0, "));
    assert_eq!(payload(&told(&mut reader, &end)), "three\nfour");
    let again = told(&mut reader, &start);
    assert!(again.starts_with("No changes since last read of a.txt lines 1-2."));

    std::fs::write(reader.dir.path().join("a.txt"), "one\n2\nthree\nfour").unwrap();
    let text = told(&mut reader, &start);
    assert!(
        text.contains(", changed since the last read, next offset 3)\none\n2\n"),
        "{text}"
    );
    // Nothing says that a longer part is there too, or a part that left the prompt.
    let all = json!({ "path": "a.txt" });
    assert_eq!(payload(&told(&mut reader, &all)), "one\n2\nthree\nfour");
    assert!(told(&mut reader, &end).starts_with("No changes"));
    reader.ask(1);
    reader.manager.compact_with_summary(1, "old");
    assert_eq!(payload(&told(&mut reader, &end)), "three\nfour");
}

#[test]
fn plan_08_shortened_result_can_be_read_again() {
    let mut reader = Reader::new("a.txt", &"some words\n".repeat(90));
    let id = reader.read(1, 90);
    let whole = reader.seen(&id);
    reader.manager.shorten_new_results(0, 300);
    reader.answered();
    let id = reader.read(1, 90);
    assert_eq!(payload(&reader.seen(&id)), payload(&whole));
}

/// A model that read "0 lines, offset 1 is past end" took the file for missing and wrote it anew.
#[test]
fn an_empty_file_is_there_and_empty() {
    let mut reader = Reader::new("__init__.py", "");
    for offset in [1, 4] {
        let id = reader.read(offset, 9);
        let text = reader.seen(&id);
        assert_eq!(text, "(__init__.py: the file exists and is empty)");
    }
    let mut reader = Reader::new("three.txt", "one\ntwo\nthree\n");
    let id = reader.read(5, 9);
    assert!(
        reader
            .seen(&id)
            .contains("has 3 lines, and the offset is past its end")
    );
    // A model that wants the rest of one long line counts on in letters. An offset counts lines.
    let mut reader = Reader::new("long.txt", &"word ".repeat(9_000));
    let id = reader.read(1_070, 9);
    assert!(
        reader
            .seen(&id)
            .contains("the rest of a long line needs its \"next cursor\"")
    );
}
