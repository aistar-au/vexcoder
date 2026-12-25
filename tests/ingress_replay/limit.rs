//! The two limits of 1 MiB: for the arguments of one call, and for one frame. Neither may depend on
//! how the network cuts the bytes. The largest piece that the HTTP library hands over is 417,792 bytes.
use super::events;
use super::judge::told;
use serde_json::{Value, json};

const LIMIT: usize = 1_048_576;
const LARGEST_PIECE: usize = 417_792;

/// Arguments whose JSON text has exactly this many bytes. A quotation mark counts two in the text
/// and four in a frame, the letter two bytes and one character.
fn arguments(bytes: usize) -> String {
    let empty = json!({ "path": "out.txt", "content": "" })
        .to_string()
        .len();
    let room = bytes - empty;
    let content = "\"é".repeat(room / 8) + &"a".repeat(room - room / 8 * 4);
    let text = json!({ "path": "out.txt", "content": content }).to_string();
    assert_eq!(text.len(), bytes);
    text
}

/// Calls one after the other, their arguments in fragments of at most `size` bytes.
fn calls(chat: bool, texts: &[&str], size: usize) -> String {
    let mut out = String::new();
    let mut send = |item: Value| out.push_str(&format!("data: {item}\n\n"));
    let part = |part: Value| json!({ "id": "m", "choices": [{ "index": 0, "delta": { "tool_calls": [part] } }] });
    for (i, text) in texts.iter().enumerate() {
        let id = format!("a{i}");
        send(match chat {
            true => part(
                json!({ "index": i, "id": id, "function": { "name": "write_file", "arguments": "" } }),
            ),
            false => {
                json!({ "type": "content_block_start", "index": i, "content_block": { "type": "tool_use", "id": id, "name": "write_file", "input": {} } })
            }
        });
        let mut rest = *text;
        while !rest.is_empty() {
            let (piece, more) = rest.split_at(rest.floor_char_boundary(size.min(rest.len())));
            send(match chat {
                true => part(json!({ "index": i, "function": { "arguments": piece } })),
                false => {
                    json!({ "type": "content_block_delta", "index": i, "delta": { "type": "input_json_delta", "partial_json": piece } })
                }
            });
            rest = more;
        }
        if !chat {
            send(json!({ "type": "content_block_stop", "index": i }));
        }
    }
    if chat {
        send(
            json!({ "id": "m", "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }] }),
        );
    } else {
        send(json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" } }));
        send(json!({ "type": "message_stop" }));
    }
    out
}

#[test]
fn arguments_up_to_the_limit_arrive_and_one_byte_more_is_an_error() {
    let all = std::env::var_os("INGRESS_ALL").is_some();
    for (chat, fragment, piece) in [true, false].into_iter().flat_map(|chat| {
        let small = (chat, if all { 4 } else { 256 }, 65_536);
        [
            small,
            (chat, 16_384, 1_448),
            (chat, 16_384, LARGEST_PIECE),
            (chat, 200_000, 65_536),
        ]
    }) {
        for bytes in [LIMIT / 2, LIMIT - 1, LIMIT, LIMIT + 1, 2 * LIMIT] {
            let name =
                format!("chat {chat}, {bytes} bytes, fragments of {fragment}, pieces of {piece}");
            let text = arguments(bytes);
            let raw = calls(chat, &[&text], fragment);
            let (told, wrong) = told(&events(raw.as_bytes().chunks(piece)));
            assert!(wrong.is_empty(), "{name}: {wrong:?}");
            assert_eq!(told.calls.len(), 1, "{name}");
            if bytes <= LIMIT {
                assert!(told.errors.is_empty(), "{name}: {:?}", told.errors);
                assert_eq!(told.calls[0].2, serde_json::from_str(&text).ok(), "{name}");
            } else {
                assert_eq!(told.errors, ["tool_arguments_too_large"], "{name}");
                assert_eq!(
                    told.calls[0].2,
                    Some(json!({})),
                    "{name}: nothing of it is passed on"
                );
            }
        }
    }
}

/// Some servers send a whole call in one frame. Below the limit for a frame it has to arrive, also
/// when the next frame has already begun in the same piece.
#[test]
fn frames_below_the_limit_arrive_however_they_are_cut() {
    for (chat, share) in [
        (true, 50),
        (true, 70),
        (true, 95),
        (false, 50),
        (false, 70),
        (false, 95),
    ] {
        // A frame is longer than the text of the arguments, because it escapes the text once more.
        let frame = |bytes| {
            calls(chat, &[&arguments(bytes)], LIMIT)
                .split("\n\n")
                .nth(1)
                .unwrap()
                .len()
        };
        let bytes = LIMIT * share / 100 * (LIMIT / 4) / frame(LIMIT / 4);
        assert!(frame(bytes) < LIMIT, "{} bytes", frame(bytes));
        let text = arguments(bytes);
        let raw = calls(chat, &[&text, &text, &text], LIMIT);
        for piece in [16_384, 65_536, LARGEST_PIECE] {
            let name = format!("chat {chat}, frames of {share} % of the limit, pieces of {piece}");
            let (told, _) = told(&events(raw.as_bytes().chunks(piece)));
            assert!(told.errors.is_empty(), "{name}: {:?}", told.errors);
            assert_eq!(told.calls.len(), 3, "{name}");
            for call in &told.calls {
                assert_eq!(call.2, serde_json::from_str(&text).ok(), "{name}");
            }
        }
    }
}

#[test]
fn a_frame_of_one_byte_more_than_the_limit_is_an_error_however_it_is_cut() {
    let raw = |extra: usize| {
        let text =
            |filler: usize| json!({ "path": "out.txt", "content": "a".repeat(filler) }).to_string();
        let frame = |filler| {
            calls(false, &[&text(filler)], 2 * LIMIT)
                .split("\n\n")
                .nth(1)
                .unwrap()
                .len()
        };
        let filler = LIMIT + extra - frame(0);
        assert_eq!(frame(filler), LIMIT + extra);
        calls(false, &[&text(filler), "{}"], 2 * LIMIT)
    };
    for (extra, end) in [(0, "\n"), (1, "\n"), (0, "\r\n"), (1, "\r\n")] {
        let raw = raw(extra).replace('\n', end);
        for piece in [65_536, 65_537, LARGEST_PIECE, 2 * LIMIT] {
            let name = format!("{extra} over the limit, line end {end:?}, pieces of {piece}");
            let events = events(raw.as_bytes().chunks(piece));
            let code = |event: &Value| event["signal"]["code"] == "sse_buffer_overflow";
            assert_eq!(events.iter().any(code), extra == 1, "{name}");
            if extra == 0 {
                assert_eq!(told(&events).0.calls.len(), 2, "{name}");
            }
        }
    }
}
