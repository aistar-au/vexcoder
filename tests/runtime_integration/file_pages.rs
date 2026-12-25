//! A file with a line that is longer than a result reaches the model whole, on both protocols. The
//! test looks at the requests that the program sent, and counts bytes by itself.
use super::*;
use std::fs;
use vexcoder::runtime::RuntimeSignal;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_long_line_arrives_without_a_gap() {
    let source = format!(
        "first\t\r\n// {}middle: 4711{}\r\n--- end ---\n(b.rs: 3 bytes from 0)\n\nlast",
        "é".repeat(2_200),
        "🦀".repeat(2_200)
    );
    for protocol in Protocol::BOTH {
        for (budget, most) in [("2500", 4), ("600", 14)] {
            let input = json!({ "path": "a.rs" }).to_string();
            let mut steps = vec![calls(vec![("first", "read_file", input)])];
            steps.extend(vec![Step::GitNext; 22]);
            let space = surfaces::Workspace::new(protocol, &script(steps)).await;
            fs::write(space.dir.path().join("a.rs"), &source).unwrap();
            let mut command = space.program();
            command.env("VEX_MAX_TOOL_RESULT_HISTORY_CHARS", budget);
            let api = api::Api::start(command).await;
            let events = api.pulse("Read a.rs", surfaces::LIMIT, async |_| {}).await;
            let run = space.finish(events);
            let pages: Vec<(String, String)> = run.requests[1..]
                .iter()
                .map(|request| told(request).pop().unwrap())
                .collect();
            let results: Vec<(&String, &String)> = run
                .envelopes
                .iter()
                .filter_map(|envelope| match &envelope.signal {
                    RuntimeSignal::ToolCallCompleted {
                        tool_call_id,
                        output,
                        ..
                    } => Some((tool_call_id, output)),
                    _ => None,
                })
                .collect();
            assert_eq!(results.len(), pages.len());
            let mut got = String::new();
            for (at, (id, text)) in pages.iter().enumerate() {
                assert!(text.chars().count() <= budget.parse().unwrap());
                // The screen and the API have what the model has.
                assert_eq!((id, text), results[at]);
                let (head, bytes) = text.split_once('\n').unwrap();
                let place = format!(" {} bytes from {}, ", bytes.len(), got.len());
                assert!(!bytes.is_empty() && head.contains(&place), "{head}");
                assert_eq!(head.ends_with(", end of the file)"), at + 1 == pages.len());
                got.push_str(bytes);
            }
            assert!(got == source, "{protocol:?} {budget}: other bytes");
            assert!((3..=most).contains(&pages.len()), "{}", pages.len());
        }
    }
}

/// The second result of the same read is shorter. The screen and the API have what the model has.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_repeated_read_is_the_same_everywhere() {
    for protocol in Protocol::BOTH {
        let input = |n: usize| json!({ "path": "a.rs", "offset": 1, "limit": n }).to_string();
        let steps = vec![
            calls(vec![("first", "read_file", input(3))]),
            calls(vec![("second", "read_file", input(2))]),
        ];
        let space = surfaces::Workspace::new(protocol, &script(steps)).await;
        fs::write(space.dir.path().join("a.rs"), "one\ntwo\nthree\n").unwrap();
        let api = api::Api::start(space.program()).await;
        let events = api.pulse("Read a.rs", surfaces::LIMIT, async |_| {}).await;
        let run = space.finish(events);
        let (id, text) = told(&run.requests[2]).pop().unwrap();
        assert!(text.starts_with("No changes since"), "{text}");
        let shown = run
            .envelopes
            .iter()
            .find_map(|envelope| match &envelope.signal {
                RuntimeSignal::ToolCallCompleted {
                    tool_call_id,
                    output,
                    ..
                } if *tool_call_id == id => Some(output.clone()),
                _ => None,
            });
        assert_eq!(shown.as_ref(), Some(&text), "{protocol:?}");
    }
}
