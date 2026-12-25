//! A piece of an answer that equals its first words is new text, not the answer from its start.
use super::*;
use crate::runtime::RuntimeSignal;

/// Pieces as a tokenizer cuts them: digits, list signs, line breaks and fences stand alone.
const ANSWERS: [&[&str]; 6] = [
    &["1", ".", " Opened", " in", " ", "1", "8", "8", "9", "."],
    &["-", " alpha", "\n", "-", " beta", "\n", "-", " gamma"],
    &[
        "```", "rust", "\n", "fn", " main", "()", " {}", "\n", "```", "\n", "Done", ".",
    ],
    &["I", "'ve", " added", " \"", "I", "daho", "\"."],
    &["a", "ab", "abc", "ab", "a"],
    &["\n", "\n", " ", " ", "x"],
];

fn stream(chat: bool, pieces: &[&str]) -> Vec<String> {
    let mut items = Vec::new();
    if !chat {
        items.push(json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }));
    }
    items.extend(pieces.iter().map(|piece| match chat {
        true => json!({ "id": "m", "choices": [{ "index": 0, "delta": { "content": piece } }] }),
        false => json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": piece } }),
    }));
    items.push(match chat {
        true => {
            json!({ "id": "m", "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }] })
        }
        false => json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" } }),
    });
    items.iter().map(|item| format!("data: {item}")).collect()
}

#[tokio::test]
async fn every_piece_reaches_the_answer_the_history_and_the_screen() -> Result<()> {
    for pieces in ANSWERS {
        for chat in [true, false] {
            let whole = pieces.concat();
            let client = MockApiClient::new(vec![stream(chat, pieces)]);
            let mut manager = ConversationManager::new_mock(
                ApiClient::new_mock(Arc::new(client)),
                HashMap::new(),
            );
            let (tx, mut rx) = mpsc::unbounded_channel();
            let answer = manager.send_message("Explain".into(), Some(&tx)).await?;
            assert_eq!(answer, whole, "answer, chat: {chat}");

            let kept = manager.api_messages.last().unwrap();
            assert!(
                matches!(&kept.content, Content::Text(text) if *text == whole),
                "history, chat: {chat}: {kept:?}"
            );
            drop(tx);
            let mut shown = Vec::new();
            while let Some(update) = rx.recv().await {
                if let UiUpdate::Signal(signal) = update
                    && let RuntimeSignal::TranscriptBlockDelta { delta, .. } = *signal
                {
                    shown.push(delta);
                }
            }
            assert_eq!(shown, pieces, "screen, chat: {chat}");
        }
    }
    Ok(())
}
