//! An answer that comes line by line, as a model writes it.

use super::provider::{Protocol, chat, chat_end, event, message_end, message_start};
use axum::body::Body;
use futures::StreamExt;
use serde_json::json;
use std::convert::Infallible;
use std::time::Duration;

const PAUSE: Duration = Duration::from_millis(20);

pub fn slowly(protocol: Protocol, prompt: usize, text: &str) -> Body {
    let lines = text.split_inclusive('\n');
    let block = |kind: &str| json!({"type": format!("content_block_{kind}"), "index": 0});
    let mut pieces: Vec<String> = match protocol {
        Protocol::ChatCompat => lines
            .map(|line| chat(json!({"content": line}), None))
            .collect(),
        Protocol::MessagesV1 => lines
            .map(|line| {
                let mut delta = block("delta");
                delta["delta"] = json!({"type": "text_delta", "text": line});
                event(delta)
            })
            .collect(),
    };
    match protocol {
        Protocol::ChatCompat => pieces.push(chat_end(prompt, "stop")),
        Protocol::MessagesV1 => {
            let mut start = block("start");
            start["content_block"] = json!({"type": "text", "text": ""});
            pieces.insert(0, message_start(prompt) + &event(start));
            pieces.push(event(block("stop")) + &message_end(prompt, "end_turn"));
        }
    }
    Body::from_stream(futures::stream::iter(pieces).then(|piece| async {
        tokio::time::sleep(PAUSE).await;
        Ok::<_, Infallible>(piece)
    }))
}
