//! One reader of streams, one parser, one internal form: every recorded answer of a real model goes
//! through the program's `StreamParser` again, and a second reader says what it holds.
//!
//! `INGRESS_RECORDS=FOLDER` adds the records of other runs. `INGRESS_ALL=1` splits every answer in
//! every way. Without it, one answer in sixty is taken for the slow parts.
#[path = "ingress_replay/cuts.rs"]
mod cuts;
#[path = "ingress_replay/judge.rs"]
mod judge;
#[path = "ingress_replay/limit.rs"]
mod limit;
#[path = "ingress_replay/made.rs"]
mod made;
#[path = "ingress_replay/reader.rs"]
mod reader;
#[path = "ingress_replay/whole.rs"]
mod whole;

use async_compression::tokio::bufread::GzipDecoder;
use made::Dice;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tokio::io::AsyncReadExt;
use vexcoder::api::stream::StreamParser;

const RECORDS: &str = "tests/fixtures/runtime_contract/inference/live";

fn files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            files(&path, found);
        } else if name.ends_with(".record.json") || name.ends_with(".record.json.gz") {
            found.push(path);
        }
    }
}

/// Every answer of every record, with a name to find it again.
fn recorded() -> Vec<(String, String)> {
    let mut paths = Vec::new();
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(RECORDS),
        &mut paths,
    );
    if let Some(more) = std::env::var_os("INGRESS_RECORDS") {
        files(Path::new(&more), &mut paths);
    }
    paths.sort();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut answers = Vec::new();
    for path in paths {
        let bytes = std::fs::read(&path).unwrap();
        let mut text = Vec::new();
        if bytes.starts_with(&[0x1f, 0x8b]) {
            runtime
                .block_on(GzipDecoder::new(&bytes[..]).read_to_end(&mut text))
                .unwrap();
        } else {
            text = bytes;
        }
        let record: Value = serde_json::from_slice(&text).unwrap();
        for (i, request) in record["requests"].as_array().unwrap().iter().enumerate() {
            if let Some(answer) = request["response"]
                .as_str()
                .filter(|answer| !answer.is_empty())
            {
                answers.push((
                    format!("{}, request {i}", path.to_string_lossy().replace('\\', "/")),
                    answer.to_string(),
                ));
            }
        }
    }
    answers
}

fn sample(answers: &[(String, String)]) -> impl Iterator<Item = &(String, String)> {
    answers
        .iter()
        .step_by(if std::env::var_os("INGRESS_ALL").is_some() {
            1
        } else {
            60
        })
}

fn events<'a>(pieces: impl IntoIterator<Item = &'a [u8]>) -> Vec<Value> {
    let mut parser = StreamParser::new();
    let mut events = Vec::new();
    for piece in pieces {
        events.extend(parser.process(piece).expect("the text is UTF-8"));
    }
    events.extend(parser.finish());
    events
        .into_iter()
        .map(|event| serde_json::to_value(event).unwrap())
        .collect()
}

fn pieces<'a>(bytes: &'a [u8], dice: &mut Dice, most: usize) -> Vec<&'a [u8]> {
    let (mut at, mut out) = (0, Vec::new());
    while at < bytes.len() {
        let end = (at + 1 + dice.below(most)).min(bytes.len());
        out.push(&bytes[at..end]);
        at = end;
    }
    out
}

/// The same answer in other forms that the SSE standard allows.
fn spellings(text: &str) -> [String; 6] {
    let frames = text.split_inclusive("\n\n");
    [
        text.replace('\n', "\r\n"),
        text.replace('\n', "\r"),
        format!("\u{feff}{text}"),
        format!("\n{text}").replace("\ndata: ", "\ndata:"),
        frames
            .clone()
            .map(|frame| format!(": alive\nid: 1\nretry: 9\nother: x\n{frame}:\n\n"))
            .collect(),
        frames
            .map(|frame| frame.replacen("data: {", "data: {\ndata: ", 1))
            .collect(),
    ]
}

#[test]
fn recorded_answers_mean_what_a_second_reader_says() {
    let answers = recorded();
    assert!(answers.len() > 700, "{} answers", answers.len());
    let mut chat = 0;
    for (name, raw) in &answers {
        let wrong = judge::judge(&reader::read(raw), &events([raw.as_bytes()]));
        assert!(wrong.is_empty(), "{name}: {wrong:?}");
        chat += usize::from(raw.contains("\"choices\""));
    }
    let bytes: usize = answers.iter().map(|(_, raw)| raw.len()).sum();
    println!(
        "second reader: {} recorded answers, {chat} of them chat, {bytes} bytes",
        answers.len()
    );
}

/// Ten answers of one pulse on each protocol. The sums were taken from the raw counts by hand: the
/// messages pulse has 7,907 new tokens and 38,655 cached ones.
#[test]
fn a_pulse_counts_its_whole_prompts_on_both_protocols() {
    let answers = recorded();
    for (run, prompts, cached) in [
        ("ee695a9-l4/fix-1-chat.", 46_709, 38_753),
        ("ee695a9-l4/fix-1-messages.", 46_562, 38_655),
    ] {
        let pulse = answers.iter().filter(|(name, _)| name.contains(run));
        let told = pulse.map(|(_, raw)| judge::told(&events([raw.as_bytes()])).0.tokens.unwrap());
        let told: Vec<_> = told.collect();
        assert_eq!(told.len(), 10, "{run}");
        assert_eq!(told.iter().map(|sum| sum.0).sum::<u64>(), prompts, "{run}");
        assert_eq!(told.iter().map(|sum| sum.1).sum::<u64>(), cached, "{run}");
    }
}

#[test]
fn the_way_bytes_arrive_changes_nothing() {
    let answers = recorded();
    let made: Vec<_> = {
        let mut dice = Dice(41);
        let both = (0..40)
            .map(|_| made::make(&mut dice))
            .flat_map(|made| [made.chat(), made.messages()]);
        both.enumerate()
            .map(|(i, raw)| (format!("made {i}"), raw))
            .collect()
    };
    let (mut dice, mut checks, mut taken) = (Dice(17), 0, 0);
    for (name, raw) in sample(&answers).chain(&made) {
        taken += 1;
        let whole = judge::told(&events([raw.as_bytes()]));
        let mut check = |raw: &str, how: &str| {
            let bytes = raw.as_bytes();
            assert_eq!(
                judge::told(&events([bytes])),
                whole,
                "{name}, {how}, at once"
            );
            assert_eq!(
                judge::told(&events(bytes.chunks(1))),
                whole,
                "{name}, {how}, byte by byte"
            );
            checks += 4;
            for most in [7, 200] {
                let some = pieces(bytes, &mut dice, most);
                assert_eq!(
                    judge::told(&events(some)),
                    whole,
                    "{name}, {how}, pieces up to {most}"
                );
            }
        };
        check(raw, "as sent");
        for (i, other) in spellings(raw).iter().enumerate() {
            check(other, &format!("spelling {i}"));
        }
    }
    println!("ways to arrive: {taken} answers, {checks} checks");
}

#[test]
fn both_protocols_give_the_same_internal_answer() {
    let mut dice = Dice(20_261_225);
    let mut several = 0;
    for i in 0..1_000 {
        let made = made::make(&mut dice);
        several += usize::from(made.calls.len() > 1);
        let mut both = Vec::new();
        for raw in [made.chat(), made.messages()] {
            let events = events([raw.as_bytes()]);
            let wrong = judge::judge(&reader::read(&raw), &events);
            assert!(wrong.is_empty(), "answer {i}: {wrong:?}\n{raw}");
            both.push(judge::told(&events).0);
        }
        assert_eq!(both[0], both[1], "answer {i}");
        // What was put in, without either reader.
        assert_eq!(
            both[0].text,
            [&made.reasoning[..], &made.text].concat(),
            "answer {i}"
        );
        let input = made
            .calls
            .iter()
            .map(|call| (call.0.to_string(), Some(call.1.clone())));
        let output = both[0]
            .calls
            .iter()
            .map(|call| (call.0.clone(), call.2.clone()));
        assert!(output.eq(input), "answer {i}");
    }
    assert!(several > 300, "{several}");
    println!("both protocols: 1000 made answers, {several} with several calls");
}

#[test]
fn a_planted_mistake_is_noticed() {
    let made = (0..).map(|seed| made::make(&mut Dice(seed + 5)));
    let made = made
        .into_iter()
        .find(|made| made.text.len() > 3 && made.calls.len() > 1)
        .unwrap();
    let raw = made.chat();
    let (answer, right) = (reader::read(&raw), events([raw.as_bytes()]));
    assert!(judge::judge(&answer, &right).is_empty());
    let mut planted = 0;
    for lost in 0..right.len() {
        let kind = &right[lost]["signal"]["type"];
        planted += 1;
        let mut events = right.clone();
        events.remove(lost);
        assert!(
            !judge::judge(&answer, &events).is_empty(),
            "nobody missed event {lost}, {kind}"
        );
        let mut events = right.clone();
        if let Some(delta) = events[lost]["signal"]["delta"]
            .as_str()
            .filter(|delta| !delta.is_empty())
        {
            events[lost]["signal"]["delta"] = format!("{delta}?").into();
            planted += 1;
            assert!(
                !judge::judge(&answer, &events).is_empty(),
                "nobody saw the change in event {lost}, {kind}"
            );
        }
    }
    println!("planted mistakes: {planted}, all noticed");
}
