use super::{ArgumentSource, NormalisedChunk, StreamTextNormaliser};
use serde_json::json;

fn parts<'a>(chunks: impl IntoIterator<Item = &'a str>) -> Vec<NormalisedChunk> {
    let mut parser = StreamTextNormaliser::new();
    for chunk in chunks {
        assert!(parser.normalise(chunk).is_empty(), "no premature release");
    }
    parser.finish()
}

fn read(text: &str) -> Vec<NormalisedChunk> {
    let whole = parts([text]);
    for at in (1..text.len()).filter(|i| text.is_char_boundary(*i)) {
        assert_eq!(parts([&text[..at], &text[at..]]), whole, "split at {at}");
    }
    let single: Vec<_> = text.chars().map(String::from).collect();
    assert_eq!(parts(single.iter().map(String::as_str)), whole);
    whole
}

fn read_all(text: &str) -> (Vec<(String, serde_json::Value)>, String) {
    let (mut calls, mut visible) = (Vec::new(), String::new());
    for chunk in read(text) {
        match chunk {
            NormalisedChunk::Text(part) => visible.push_str(&part),
            NormalisedChunk::TaggedToolCall { name, input, .. } => calls.push((name, input)),
            other => panic!("unexpected {other:?}"),
        }
    }
    (calls, visible)
}
const XML: &str = "<function=f><parameter=a>1</parameter></function>";

#[test]
fn plan_05_examples_in_code_stay_text() {
    for text in [
        format!("```\n{XML}\n```\n"),
        format!("```xml\n{XML}\n```"),
        format!("~~~\n```\n{XML}\n~~~\n"),
        format!("- list\n  ```\n  {XML}\n  ```\n"),
        format!("> ```\n> {XML}\n"),
        format!("Use `{XML}` here"),
        format!("Use ``{XML}`` here"),
        "`<tool_call>` opens a call, a < b".to_string(),
        "```\n<tool_call>{\"name\":\"f\",\"arguments\":{}}</tool_call>\n```".to_string(),
    ] {
        assert_eq!(read_all(&text), (vec![], text.clone()));
    }
}

#[test]
fn plan_05_calls_after_code_still_run() {
    for before in [
        "```\nx\n```\n",
        "a `b` c ",
        "```a``` ",
        "it`s\n",
        "~/x ",
        "5 ` 3\n",
    ] {
        let (calls, text) = read_all(&format!("{before}{XML}"));
        assert_eq!(
            calls,
            vec![("f".to_string(), json!({ "a": "1" }))],
            "{before:?}"
        );
        assert_eq!(text, before);
    }
}

#[test]
fn plan_05_values_keep_their_text() {
    for value in [
        "",
        " a ",
        "\n\n",
        "00123",
        "false",
        "null",
        "[\"a\"]",
        "a\r\nb",
        "&lt;b&gt;",
        "é漢",
        "</function>",
        "<parameter=x>",
        "```\n<function=g></function>\n```",
        "\"q\"",
    ] {
        let text = format!(
            "<tool_call>\n<function=f>\n<parameter=a>\n{value}\n</parameter>\n</function>\n</tool_call>"
        );
        let (calls, _) = read_all(&text);
        assert_eq!(
            calls,
            vec![("f".to_string(), json!({ "a": value }))],
            "{value:?}"
        );
    }
}

#[test]
fn normalise_json_and_parameters_preserves_provenance() {
    let json = r#"<tool_call>{"name":"f","parameters":{"a":"x\\"}}</tool_call>"#;
    let escaped = r#"<tool_call>{"name":"f","arguments":"{\"a\":\"</tool_call>\"}"}</tool_call>"#;
    let body = r#"<function=f>{"a":"</function>"}</function>"#;
    let quoted = r#"<tool_call>{"name":"f","arguments":{"a":"x\"</tool_call>"}}</tool_call>"#;
    for (call, source, expected) in [
        (json, ArgumentSource::Json, json!({"a":"x\\"})),
        (escaped, ArgumentSource::Json, json!({"a":"</tool_call>"})),
        (body, ArgumentSource::Json, json!({"a":"</function>"})),
        (quoted, ArgumentSource::Json, json!({"a":"x\"</tool_call>"})),
        (XML, ArgumentSource::TaggedText, json!({"a":"1"})),
    ] {
        let input = format!("before{call}after");
        assert_eq!(
            read(&input),
            vec![
                NormalisedChunk::Text("before".into()),
                NormalisedChunk::TaggedToolCall {
                    name: "f".into(),
                    input: expected,
                    source,
                    text: call.into()
                },
                NormalisedChunk::Text("after".into())
            ]
        );
    }
}

#[test]
fn wrapped_functions_preserve_exact_bytes_and_order() {
    let body = format!("<tool_call>\r\n{XML}\n<function=g>{{\"a\":2}}</function>\r\n</tool_call>");
    let chunks = read(&body);
    let mut original = String::new();
    let mut names = Vec::new();
    for chunk in chunks {
        let NormalisedChunk::TaggedToolCall { name, text, .. } = chunk else {
            panic!()
        };
        names.push(name);
        original.push_str(&text);
    }
    assert_eq!(names, ["f", "g"]);
    assert_eq!(original, body);
}

#[test]
fn invalid_calls_never_default_to_empty_arguments() {
    for bad in [
        r#"<tool_call>{"name":"f","arguments":{</tool_call>"#,
        r#"<tool_call>{"name":"f","arguments":"no"}</tool_call>"#,
        r#"<tool_call>{"name":"f","arguments":null}</tool_call>"#,
        r#"<tool_call>{"name":"f","arguments":{},"parameters":{}}</tool_call>"#,
        r#"<tool_call>{"name":"f","arguments":{},"other":3}</tool_call>"#,
        r#"<tool_call>{"name":"f","arguments":{"a":[{"k":1,"\u006b":1}]}}</tool_call>"#,
        r#"<tool_call>{"name":"f","arguments":"{\"a\":1,\"a\":2}"}</tool_call>"#,
        r#"<tool_call>{"name":"f"}</tool_call>"#,
        r#"<tool_call>{"name":"f""#,
        "<function=f><parameter=a>1",
        "<function=f><parameter=a>1</parameter><parameter=a>2</parameter></function>",
        "<function=f><parameter=a>1</parameter>garbage</function>",
        "<function=f>{}<parameter=a>1</parameter></function>",
        "<function=f>garbage</function>",
        "<tool_call><function=f>{}</function>",
        "<tool_call><function=f>{}</function>extra</tool_call>",
        "<tool_call><function=f>{}</function><function=g>{</function></tool_call>",
    ] {
        assert_eq!(read(bad), vec![NormalisedChunk::BrokenCall], "{bad}");
    }
}

#[test]
fn unclassified_reasoning_cannot_authorize_calls() {
    for prefix in ["", "<think>"] {
        let text = format!("{prefix}secret {XML}</think>public");
        assert_eq!(
            read(&text),
            vec![
                NormalisedChunk::Reasoning,
                NormalisedChunk::Text("public".into())
            ]
        );
    }
    assert_eq!(read("<think>secret"), vec![NormalisedChunk::Reasoning]);
    assert_eq!(read_all("outside `</think>`").1, "outside `</think>`");
}

#[test]
fn classify_reasoning_before_decoding_calls() {
    for prefix in ["<tool_call>broken", "<function=read_file>", XML] {
        let input = format!("{prefix}</think>public");
        for split in 0..=input.len() {
            let mut parser = StreamTextNormaliser::new();
            for part in [&input[..split], &input[split..]] {
                assert!(parser.normalise(part).is_empty());
            }
            assert_eq!(
                parser.finish(),
                [
                    NormalisedChunk::Reasoning,
                    NormalisedChunk::Text("public".into())
                ]
            );
        }
    }
    assert_eq!(
        read_all("a `</think>` b"),
        (vec![], "a `</think>` b".into())
    );
    assert_eq!(read("<think>private"), vec![NormalisedChunk::Reasoning]);
}
