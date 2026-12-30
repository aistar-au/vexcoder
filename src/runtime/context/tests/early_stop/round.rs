use super::*;
use std::process::Command;

pub(super) async fn attached_pid(session: &mut Session) -> u32 {
    let mut attached = None;
    wait_for(&mut session.updates, |update| {
        if let UiUpdate::CommandSessionAttached { pid, .. } = update {
            attached = *pid;
            return true;
        }
        false
    })
    .await;
    let pid = attached.expect("missing child PID");
    assert!(alive(pid), "child {pid} already exited before cancellation");
    pid
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    let result = Command::new("kill")
        .args(["-0", &pid.to_string()])
        .output()
        .unwrap();
    assert!(matches!(result.status.code(), Some(0 | 1)));
    result.status.success()
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    let result = Command::new("tasklist")
        .args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")])
        .output()
        .unwrap();
    assert!(result.status.success());
    let csv = String::from_utf8_lossy(&result.stdout);
    let field = format!("\"{pid}\"");
    csv.lines()
        .any(|row| row.split(',').nth(1) == Some(field.as_str()))
}

pub(super) async fn assert_stopped(pid: u32) {
    // The runner reaps asynchronously. This checks the attached process only.
    tokio::time::timeout(Duration::from_secs(5), async {
        while alive(pid) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("attached process {pid} survived cancellation"));
}

#[tokio::test]
async fn plan_00_completed_write_survives_cancel() {
    for protocol in PROTOCOLS {
        let calls = [
            (
                "write_file",
                json!({"path":"result.txt","content":"first write"}),
            ),
            ("run_command", slow_command()),
        ];
        let mut session = Session::new(protocol, Some(tool_round(protocol, &calls))).await;
        session.ctx.start_pulse("first question".into());
        let pid = attached_pid(&mut session).await;
        assert_eq!(
            std::fs::read_to_string(session.workspace.path().join("result.txt")).unwrap(),
            "first write"
        );
        let (request, outcomes) = session.cancel_then_ask_again(Some(pid)).await;
        assert_eq!(outcomes, [PulseOutcome::Cancelled, PulseOutcome::Completed]);
        let seen = calls_and_answers(&request);
        assert_eq!(seen.len(), 4);
        assert_eq!(seen[0], ("call", "call_0".into()));
        assert_eq!(seen[1], ("call", "call_1".into()));
        assert_ne!(seen[0].1, seen[1].1);
        assert_eq!(seen[2], ("answer", seen[0].1.clone()));
        assert_eq!(seen[3], ("answer", seen[1].1.clone()));
        let messages = request["messages"].as_array().unwrap();
        let answers: Vec<_> = messages
            .iter()
            .flat_map(|m| {
                if m["role"] == "tool" {
                    vec![m]
                } else {
                    m["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|b| b["type"] == "tool_result")
                        .collect()
                }
            })
            .collect();
        assert_eq!(answers.len(), 2);
        assert!(
            answers[0]["content"]
                .to_string()
                .contains("Wrote result.txt"),
            "{protocol:?}: {answers:?}"
        );
        assert_ne!(answers[0]["is_error"], true);
        assert!(
            answers[1]["content"]
                .to_string()
                .contains("outcome unknown")
        );
        if protocol == ModelProtocol::MessagesV1 {
            assert_eq!(answers[1]["is_error"], true);
        }
    }
}

// Optional compatibility check. Send the exact captured second request only
// to an explicitly selected loopback port. No tool in the reply is executed.
pub(super) async fn check_native_server(protocol: ModelProtocol, request: &Value) {
    let Ok(port) = std::env::var("VEX_P00_LOOPBACK_PORT") else {
        return;
    };
    let port = port.parse::<u16>().unwrap();
    let path = match protocol {
        ModelProtocol::ChatCompat => "chat/completions",
        ModelProtocol::MessagesV1 => "messages",
    };
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(90))
        .build()
        .unwrap();
    let response = client
        .post(format!("http://127.0.0.1:{port}/v1/{path}"))
        .json(request)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let text = response.text().await.unwrap();
    assert!(status.is_success(), "{protocol:?}: {status} {text}");
    let end = match protocol {
        ModelProtocol::ChatCompat => "data: [DONE]",
        ModelProtocol::MessagesV1 => "message_stop",
    };
    assert!(text.contains(end), "incomplete {protocol:?} response");
    eprintln!("native /v1/{path} {status} {end}");
}

/// Tool calls and tool answers in the order the model server sees them.
pub(super) fn calls_and_answers(request: &Value) -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    let mut add = |kind, id: &Value| found.push((kind, id.as_str().unwrap().to_string()));
    for message in request["messages"].as_array().unwrap() {
        for call in message["tool_calls"].as_array().into_iter().flatten() {
            add("call", &call["id"]);
        }
        if message["role"] == "tool" {
            add("answer", &message["tool_call_id"]);
        }
        for block in message["content"].as_array().into_iter().flatten() {
            match block["type"].as_str() {
                Some("tool_use") => add("call", &block["id"]),
                Some("tool_result") => add("answer", &block["tool_use_id"]),
                _ => {}
            }
        }
    }
    found
}

/// Trigger cancellation in the poll that returns EOF. On the current-thread
/// runtime the worker finishes before the supervisor can observe either event.
pub(super) struct CancelAtEof(pub(super) CancellationToken, pub(super) MockApiClient);

impl MockStreamProducer for CancelAtEof {
    fn create_mock_stream(&self, messages: &[ApiMessage]) -> anyhow::Result<SignalStream> {
        let mut stream = self.1.create_mock_stream(messages)?;
        let cancel = self.0.clone();
        Ok(Box::pin(futures::stream::poll_fn(move |cx| {
            let item = stream.as_mut().poll_next(cx);
            if matches!(item, std::task::Poll::Ready(None)) {
                cancel.cancel();
            }
            item
        })))
    }
}

#[tokio::test]
async fn plan_00_completion_and_cancel_record_once() {
    let cancel = CancellationToken::new();
    let mock = MockApiClient::new(vec![vec![answer(ModelProtocol::ChatCompat)]; 2]);
    let client = ApiClient::new_mock(Arc::new(CancelAtEof(cancel.clone(), mock)));
    let (tx, mut updates) = crate::runtime::inbox::channel();
    let manager = ConversationManager::new_mock(client, HashMap::new());
    let mut ctx = RuntimeContext::new(manager, tx, cancel.clone());
    ctx.start_pulse("first question".into());
    wait_for(&mut updates, is_complete).await;
    assert!(cancel.is_cancelled(), "EOF trigger was not reached");
    assert_eq!(outcomes(&ctx).await, [PulseOutcome::Completed]);
    assert!(
        ctx.session_tokens_rollup().input > 0,
        "completed usage lost"
    );
    assert!(updates.try_recv().is_err());
    ctx.cancel_pulse(); // Install a fresh token for the next pulse.
    ctx.start_pulse("next question".into());
    wait_for(&mut updates, is_complete).await;
    assert_eq!(
        outcomes(&ctx).await,
        [PulseOutcome::Completed, PulseOutcome::Completed]
    );
    assert!(updates.try_recv().is_err());
}

#[tokio::test]
async fn plan_00_text_form_write_survives_cancel() {
    for protocol in PROTOCOLS {
        let slow = slow_command();
        let text = format!(
            "<tool_call>{}</tool_call>\n<tool_call>{}</tool_call>",
            json!({"name":"write_file","arguments":{"path":"result.txt","content":"first write"}}),
            json!({"name":"run_command","arguments":slow}),
        );
        let frames = match protocol {
            ModelProtocol::ChatCompat => events(&[
                json!({"choices":[{"index":0,"finish_reason":null,"delta":{"content":text}}]}),
                json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}),
            ]),
            ModelProtocol::MessagesV1 => events(&[
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":text}}),
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
                json!({"type":"message_stop"}),
            ]),
        };
        let mut session = Session::new(protocol, Some(frames)).await;
        session.ctx.start_pulse("first question".into());
        let pid = attached_pid(&mut session).await;
        assert_eq!(
            std::fs::read_to_string(session.workspace.path().join("result.txt")).unwrap(),
            "first write"
        );
        let (request, outcomes) = session.cancel_then_ask_again(Some(pid)).await;
        assert_eq!(outcomes, [PulseOutcome::Cancelled, PulseOutcome::Completed]);
        let messages = request["messages"].to_string();
        assert!(
            messages.contains("Wrote result.txt"),
            "{protocol:?}: the finished write is missing from the next request"
        );
        assert!(
            messages.contains("outcome unknown"),
            "{protocol:?}: the interrupted command is missing from the next request"
        );
    }
}
