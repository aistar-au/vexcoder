//! What goes out. The two protocols write one conversation in two forms, so each request is read
//! back here into one form. A field that this reader does not know fails the row.

use super::*;
use serde_json::Value;

/// Asked of a local server only. The messages protocol has no field for them.
const CHAT_ONLY: [&str; 5] = [
    "cache_prompt",
    "parallel_tool_calls",
    "return_progress",
    "stream_options",
    "timings_per_token",
];

/// The folder of a run has a name of its own.
fn text(value: &Value) -> Value {
    let mut parts = value.as_str().expect("a text").split(".tmp");
    let first = parts.next().unwrap_or_default().to_string();
    parts
        .fold(first, |text, part| {
            text + "FOLDER" + part.get(6..).unwrap_or_default()
        })
        .into()
}

fn chat_message(message: &Value, turns: &mut Vec<Value>) {
    let role = &message["role"];
    if role == "tool" {
        let result = text(&message["content"]);
        turns.push(json!(["user", "result", message["tool_call_id"], result]));
        return;
    }
    if !message["content"].is_null() {
        turns.push(json!([role, "text", text(&message["content"])]));
    }
    for call in message["tool_calls"].as_array().into_iter().flatten() {
        assert_eq!(call["type"], "function");
        let call_text = call["function"]["arguments"].as_str().unwrap();
        let arguments: Value = serde_json::from_str(call_text).expect("arguments are JSON");
        turns.push(json!([
            role,
            "call",
            call["id"],
            call["function"]["name"],
            arguments
        ]));
    }
}

fn messages_message(message: &Value, turns: &mut Vec<Value>) {
    let role = &message["role"];
    let Some(blocks) = message["content"].as_array() else {
        turns.push(json!([role, "text", text(&message["content"])]));
        return;
    };
    for block in blocks {
        turns.push(match block["type"].as_str().unwrap() {
            "text" => json!([role, "text", text(&block["text"])]),
            "tool_use" => json!([role, "call", block["id"], block["name"], block["input"]]),
            "tool_result" => {
                let result = text(&block["content"]);
                // Chat has no field for it, so the text has to say it.
                if block["is_error"] == true {
                    let says = result.as_str().unwrap().to_lowercase();
                    let words = ["error", "fail", "denied", "not run", "invalid", "must"];
                    assert!(words.iter().any(|word| says.contains(word)), "{says}");
                }
                json!([role, "result", block["tool_use_id"], result])
            }
            kind => panic!("a block of the kind {kind}"),
        });
    }
}

/// A request without the words of its protocol.
pub fn said(request: &Value) -> Value {
    let mut rest = request.as_object().unwrap().clone();
    let mut take = |name: &str| rest.remove(name).unwrap_or_default();
    let (messages, tools, system) = (take("messages"), take("tools"), take("system"));
    let (choice, chat) = (take("tool_choice"), system.is_null());
    let mut messages = messages.as_array().unwrap().iter();
    let system = if chat {
        let first = messages.next().unwrap();
        assert_eq!(first["role"], "system");
        first["content"].clone()
    } else {
        system
    };
    let mut turns = Vec::new();
    for message in messages {
        assert_ne!(message["role"], "system", "one text for the system");
        if chat {
            chat_message(message, &mut turns);
        } else {
            messages_message(message, &mut turns);
        }
    }
    let tools = tools.as_array().into_iter().flatten().map(|tool| {
        let (tool, schema) = if chat {
            assert_eq!(tool["type"], "function");
            (&tool["function"], "parameters")
        } else {
            (tool, "input_schema")
        };
        json!([tool["name"], tool["description"], tool[schema]])
    });
    let tools: Vec<Value> = tools.collect();
    assert_eq!(if chat { &choice } else { &choice["type"] }, "auto");
    if chat {
        rest.retain(|name, _| !CHAT_ONLY.contains(&name.as_str()));
    }
    let known = ["model", "max_tokens", "temperature", "top_p", "stream"];
    for name in rest.keys() {
        assert!(known.contains(&name.as_str()), "a field {name}");
    }
    json!({ "system": text(&system), "turns": turns, "tools": tools, "rest": rest })
}

/// What the server says that a prompt had: one token for four bytes of what it says, whatever the
/// protocol. A count of real tokens would change with the name of the temporary folder.
pub fn prompt_tokens(request: &Value) -> usize {
    said(request).to_string().len() / 4
}

/// The part of a prompt that came from the cache of the server. It is most of it, as in every
/// request after the first one of a real pulse.
pub fn cached(prompt: usize) -> usize {
    prompt / 8 * 7
}

/// Most of every prompt comes from the cache of the server, and the pulse does not fit into its
/// window. `row` compares the requests on both protocols, so the same history is kept and the
/// same room is left for each answer. That room comes from the estimate of the prompt.
#[tokio::test(flavor = "multi_thread")]
async fn a_large_cached_part_changes_no_estimate_and_no_history() {
    let step = |round: usize| {
        let id = ["p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8"][round];
        let content = format!("round {round}, one two three four five six seven\n").repeat(60);
        let input = json!({"path": "out.txt", "content": content});
        calls(vec![(id, "write_file", input.to_string())])
    };
    let long = Script {
        window: Some(8_192),
        ..script((0..8).map(step).collect())
    };
    row(long, |runs| {
        // Only the TUI is told that history was removed. No event says it, so a user of the local
        // API or of headless does not learn it.
        let removed = std::mem::take(&mut runs.tui.saved.context_compaction);
        assert!(!removed.is_empty(), "the history was cut");
        let run = &runs.tui.run;
        assert_eq!(ends(run), vec![Complete; 8]);
        let requests: Vec<Value> = run.requests.iter().map(said).collect();
        let kept = |round: usize, word: &str| requests[round]["turns"].to_string().contains(word);
        assert!(kept(1, "round 0"), "nothing is cut before it has to be");
        assert!(!kept(8, "round 0"), "the oldest exchange was cut");
        assert!(kept(8, "round 7"), "the newest one stays");
        let room = |request: &Value| request["rest"]["max_tokens"].as_u64().unwrap();
        assert!(room(&requests[1]) < 4_096, "the window sets the room");

        // The sum of what the server said, once for each request.
        let tokens = runs.tui.saved.pulses[0].tokens;
        let prompts = run.requests.iter().map(prompt_tokens);
        assert_eq!(tokens.input, prompts.sum::<usize>() as u64);
        let cached = tokens.cache_read_input_tokens;
        assert!(cached > tokens.input / 2 && cached < tokens.input);
    })
    .await;
}
