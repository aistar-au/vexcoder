use axum::{Json, Router, routing::post};
use serde_json::{Value, json};
use std::process::Stdio;
use std::time::Duration;

#[tokio::test]
async fn model_only_exec_without_git_gh_or_credentials() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("empty");
    std::fs::create_dir(&path).unwrap();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let url = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    let app = Router::new().route("/v1/chat/completions", post(|headers: axum::http::HeaderMap, Json(body): Json<Value>| async move {
        assert!(!headers.contains_key("authorization"));
        assert!(!headers.contains_key("x-api-key"));
        assert_eq!(body["model"], "fixture");
        let text = json!({"id":"c6","model":"fixture","object":"chat.completion.chunk","created":1,
            "choices":[{"index":0,"delta":{"role":"assistant","content":"MODEL_ONLY_OK"},"finish_reason":null}]});
        let stop = json!({"id":"c6","model":"fixture","object":"chat.completion.chunk","created":1,
            "choices":[{"index":0,"delta":{},"finish_reason":"stop"}]});
        ([("content-type","text/event-stream")], format!("data: {text}\n\ndata: {stop}\n\ndata: [DONE]\n\n"))
    }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_vex"));
    command
        .current_dir(root.path())
        .env_clear()
        .env("VEX_KEYRING_DISABLED", "1")
        .env("HOME", root.path())
        .env("USERPROFILE", root.path())
        .env("PATH", &path)
        .env("VEX_MODEL_NAME", "fixture")
        .env("VEX_MODEL_PROTOCOL", "chat-compat")
        .env("VEX_MODEL_URL", url)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .args(["-p", "Return the fixture string", "-m", "jsonl", "exec"]);
    #[cfg(windows)]
    command.env("SystemRoot", std::env::var_os("SystemRoot").unwrap());
    let result = tokio::time::timeout(Duration::from_secs(30), command.output()).await;
    server.abort();
    let _ = server.await;
    let output = result.expect("model-only exec timed out").unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let records: Vec<Value> = serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0]["response"], "MODEL_ONLY_OK");
    assert_eq!(records[0]["command_history"], json!([]));
    assert_eq!(records[1]["status"], "Completed");
    assert_eq!(records[1]["total_turns"], 1);
    assert_eq!(records[1]["changed_files"], json!([]));
}
