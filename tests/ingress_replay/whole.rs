//! An answer that comes as one JSON document, because the server sends no stream. It must give the
//! same events as the stream: there is one parser for both. Every recorded answer is sent as one
//! document on both protocols, over HTTP and through the client of the program.
use super::{judge, reader, recorded};
use axum::{Json, Router, extract::State};
use futures::StreamExt;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use vexcoder::api::ApiClient;
use vexcoder::config::Config;
use vexcoder::runtime::ModelProtocol;
use vexcoder::types::{ApiMessage, Content};

/// The answer as a server writes it without a stream.
fn chat(answer: &reader::Answer) -> Value {
    let calls = answer.calls.iter().enumerate().map(|(i, call)| {
        json!({ "id": format!("c{i}"), "type": "function",
            "function": { "name": call.name, "arguments": call.text } })
    });
    let mut message = json!({ "role": "assistant", "content": null });
    if !answer.text.is_empty() {
        message["content"] = answer.text.concat().into();
    }
    if !answer.calls.is_empty() {
        message["tool_calls"] = calls.collect();
    }
    let reason = match answer.ended.unwrap() {
        "call" => "tool_calls",
        "limit" => "length",
        _ => "stop",
    };
    let (prompt, cached, written) = answer.tokens.unwrap();
    json!({ "id": "m", "object": "chat.completion", "created": 1, "model": "x",
        "choices": [{ "index": 0, "message": message, "finish_reason": reason }],
        "usage": { "prompt_tokens": prompt, "completion_tokens": written,
            "prompt_tokens_details": { "cached_tokens": cached } } })
}

fn messages(answer: &reader::Answer) -> Value {
    let mut blocks = Vec::new();
    if !answer.text.is_empty() {
        blocks.push(json!({ "type": "text", "text": answer.text.concat() }));
    }
    for (i, call) in answer.calls.iter().enumerate() {
        let input = call.input().unwrap();
        blocks.push(
            json!({ "type": "tool_use", "id": format!("c{i}"), "name": call.name, "input": input }),
        );
    }
    let reason = match answer.ended.unwrap() {
        "call" => "tool_use",
        "limit" => "max_tokens",
        _ => "end_turn",
    };
    let (prompt, cached, written) = answer.tokens.unwrap();
    json!({ "id": "m", "type": "message", "role": "assistant", "model": "x", "content": blocks,
        "stop_reason": reason, "stop_sequence": null, "usage": { "input_tokens": prompt - cached,
            "cache_read_input_tokens": cached, "output_tokens": written } })
}

type Document = Arc<Mutex<Value>>;

async fn answer(State(document): State<Document>) -> Json<Value> {
    Json(document.lock().unwrap().clone())
}

#[test]
fn an_answer_without_a_stream_gives_the_same_events() {
    let answers = recorded();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(send_as_documents(answers));
}

async fn send_as_documents(answers: Vec<(String, String)>) {
    let document = Document::default();
    let router = Router::new()
        .fallback(answer)
        .with_state(Arc::clone(&document));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = |protocol, path: &str| {
        let mut config = Config::default_for_tui();
        config.model_protocol = protocol;
        config.model_url = format!("http://{address}/v1/{path}");
        ApiClient::new(&config).unwrap()
    };
    let clients = [
        client(ModelProtocol::ChatCompat, "chat/completions"),
        client(ModelProtocol::MessagesV1, "messages"),
    ];
    let question = [ApiMessage {
        role: "user".into(),
        content: Content::Text("?".into()),
        cache_hint: None,
    }];
    let (mut sent, mut with_calls) = (0, 0);
    for (name, raw) in answers {
        let streamed = reader::read(&raw);
        // One document of the messages protocol cannot hold broken arguments, and a server sends
        // none for an answer that it did not finish.
        let whole = streamed.calls.iter().all(|call| call.input().is_some());
        if !whole || streamed.ended.is_none() || streamed.tokens.is_none() {
            continue;
        }
        sent += 1;
        with_calls += usize::from(!streamed.calls.is_empty());
        let expected = judge::expected(&streamed);
        for (client, as_document) in clients.iter().zip([chat, messages]) {
            *document.lock().unwrap() = as_document(&streamed);
            let events = client.create_stream(&question).await.unwrap();
            let events: Vec<Value> = events
                .map(|event| serde_json::to_value(event.unwrap()).unwrap())
                .collect()
                .await;
            let (told, wrong) = judge::told(&events);
            let order = || -> Vec<_> {
                let name = |event: &Value| format!("{} {}", event["seq"], event["signal"]["type"]);
                events.iter().map(name).collect()
            };
            assert!(wrong.is_empty(), "{name}: {wrong:?}, {:?}", order());
            assert_eq!(told.text.concat(), expected.text.concat(), "{name}");
            let calls = |told: &judge::Told| -> Vec<_> {
                let calls = told.calls.iter();
                calls.map(|call| (call.0.clone(), call.2.clone())).collect()
            };
            assert_eq!(calls(&told), calls(&expected), "{name}");
            let rest = |told: judge::Told| (told.ended, told.errors, told.tokens);
            assert_eq!(rest(told), rest(expected.clone()), "{name}");
        }
    }
    server.abort();
    assert!(with_calls > 500, "{with_calls}");
    println!("without a stream: {sent} answers on both protocols, {with_calls} of them with calls");
}
