use super::*;
use serde_json::json;

#[test]
fn evidence_text_fallback_is_not_a_second_value() {
    let result: CallToolResult = serde_json::from_value(json!({
        "structuredContent":{"count":17},
        "content":[{"type":"text","text":"{\"count\":17}"}]
    }))
    .unwrap();
    let display = evidence::convert(&result, None).as_result().unwrap();
    assert_eq!(display.matches("count").count(), 1);
}

#[test]
fn evidence_media_bytes_stay_out_of_projection() {
    let result: CallToolResult = serde_json::from_value(json!({
        "content":[{"type":"image","mimeType":"image/png","data":"YWJjZA=="}]
    }))
    .unwrap();
    let display = evidence::convert(&result, None).as_result().unwrap();
    assert!(!display.contains("YWJjZA=="));
}

fn fixture(value: Value) -> Evidence {
    evidence::convert(&serde_json::from_value(value).unwrap(), None)
}

#[test]
fn evidence_plain_text_projection() {
    let e = fixture(json!({"content":[{"type":"text","text":"plain"}]}));
    assert_eq!(e.source, Source::Mcp);
    assert_eq!(e.as_result().unwrap(), "plain");
}

#[test]
fn evidence_structured_only_projection() {
    let value = json!({"structuredContent":{"count":17},"content":[]});
    let result = serde_json::from_value(value).unwrap();
    let valid = evidence::convert(&result, Some(&json!({"required":["count"]})));
    assert_eq!(valid.structured, Some(json!({"count":17})));
    let invalid = evidence::convert(&result, Some(&json!({"required":["other"]})));
    assert_eq!(invalid.outcome, Outcome::InvalidOutput);
    assert!(invalid.structured.is_none());
}

#[test]
fn evidence_resource_keeps_reference() {
    let value = json!({"content":[{"type":"resource","resource":{"uri":"fixture://example/a","mimeType":"text/plain","text":"body"}}]});
    let result = fixture(value);
    assert_eq!(result.projection(), "body");
    assert!(
        matches!(&result.parts[0],crate::tool_evidence::Part::Resource{uri:Some(uri),..} if uri=="fixture://example/a")
    );
}

#[test]
fn evidence_tool_error_retains_category() {
    let result = fixture(json!({"isError":true,"content":[{"type":"text","text":"fixture"}]}));
    assert_eq!(result.outcome, Outcome::ToolError);
    assert_eq!(result.projection(), "fixture");
    assert_eq!(
        result.as_result().unwrap_err().downcast_ref::<Outcome>(),
        Some(&Outcome::ToolError)
    );
}

#[cfg(unix)]
#[tokio::test]
async fn evidence_timeout_remains_distinct() {
    let config=McpServerConfig{
        name:"fixture".into(), transport:McpTransport::Stdio,
        command:Some("/bin/sh".into()),
        args:vec!["-c".into(),r#"
while read -r payload; do
 case "$payload" in
 *'"method":"initialize"'*) echo '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"fixture","version":"1"}}}' ;;
 *'"method":"tools/list"'*) echo '{"jsonrpc":"2.0","id":1,"result":{"tools":[{"name":"read","inputSchema":{"type":"object"}}]}}' ;;
 *'"method":"tools/call"'*) : ;;
 esac
done"#.into()],
        headers:Default::default(),url:None,timeout_secs:Some(3)
    };
    let registry = timeout(Duration::from_secs(5), McpRegistry::connect_all(&[config]))
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let elapsed = timeout(
        Duration::from_millis(100),
        registry.call_tool("mcp.fixture.read", &json!({})),
    )
    .await;
    registry.shutdown().await;
    assert!(elapsed.is_err(), "expected caller deadline");
}

#[test]
fn plan_05_evidence() {
    use crate::tool_evidence::{Omission, Part};
    let text = |s: &str| json!({"type":"text","text":s});
    let value = json!({"n":7});
    for (structured, parts, expected) in [
        (None, vec![text("plain")], "plain"),
        (Some(value.clone()), vec![], r#"{"n":7}"#),
        (
            Some(value.clone()),
            vec![text(&value.to_string())],
            r#"{"n":7}"#,
        ),
    ] {
        let mut input = json!({"content":parts});
        if let Some(data) = &structured {
            input["structuredContent"] = data.clone();
        }
        let e = fixture(input);
        if structured.is_none() {
            assert!(matches!(e.parts.as_slice(),[Part::Text{text}] if text=="plain"));
        }
        assert_eq!(e.outcome, Outcome::Success);
        assert_eq!(e.structured, structured);
        if structured.is_some() && !parts.is_empty() {
            assert!(matches!(e.parts.as_slice(), [Part::StructuredFallback]));
        }
        assert_eq!(e.as_result().unwrap(), expected);
    }
    let with_resource = fixture(
        json!({"content":[{"type":"resource","resource":{"uri":"fixture://site/detail?token=HIDDEN","mimeType":"text/plain","text":"body"}}]}),
    );
    assert!(
        matches!(&with_resource.parts[0],Part::Resource{uri:Some(uri),mime:Some(mime),text:Some(body)} if uri=="fixture://site/detail"&&mime=="text/plain"&&body=="body")
    );
    let media =
        fixture(json!({"content":[{"type":"image","mimeType":"image/png","data":"YWJjZA=="}]}));
    assert!(
        matches!(&media.parts[0],Part::Media{reason:Omission::Binary,mime:Some(m)} if m=="image/png")
    );
    assert!(!serde_json::to_string(&media).unwrap().contains("YWJjZA=="));
    assert_eq!(media.as_result().unwrap(), "[content omitted]");
    let err = fixture(json!({"isError":true,"content":[text("select another row")]}));
    let error = err.as_result().unwrap_err();
    assert_eq!(error.to_string(), "select another row");
    assert_eq!(error.downcast_ref::<Outcome>(), Some(&Outcome::ToolError));
    for (outcome, notice) in [
        (Outcome::Transport, "Transport failed"),
        (Outcome::Timeout, "Tool timed out"),
    ] {
        let e = Evidence::new(Source::Mcp, outcome.clone());
        let error = e.as_result().unwrap_err();
        assert_eq!(error.to_string(), notice);
        assert_eq!(error.downcast_ref::<Outcome>(), Some(&outcome));
    }
}

#[test]
fn model_text_and_public_evidence_have_separate_limits() {
    use crate::tool_evidence::{Omission, Part};
    let rows = "row ".repeat(5000);
    let e = fixture(json!({"content":[{"type":"text","text":rows}]}));
    assert_eq!(e.as_result().unwrap().len(), rows.len());
    assert!(matches!(
        e.parts.as_slice(),
        [Part::Omitted {
            reason: Omission::Budget
        }]
    ));
    let wire = serde_json::to_string(&e).unwrap();
    assert!(!wire.contains("row ") && !wire.contains("full_text"));
    assert_eq!(e.projection(), "[content omitted]");
    let v = json!({"count":2,"nested":[{"password":"PRIVATE","note":"keep"}],"image":"x".repeat(4097),"object":"data:opaque","_meta":{"id":"PRIVATE"},"result_type":"PRIVATE","signature":"PRIVATE"});
    let e =
        fixture(json!({"content":[{"type":"text","text":v.to_string()}],"structuredContent":v}));
    let shown = e.as_result().unwrap();
    let body: Value = serde_json::from_str(&shown).unwrap();
    assert_eq!(body["nested"][0]["password"], "[not shown]");
    assert_eq!(body["nested"][0]["note"], "keep");
    assert_eq!(body["image"], "[4097 bytes not shown]");
    assert_eq!(body["object"], "[11 bytes not shown]");
    assert!(
        !shown.contains("PRIVATE") && !shown.contains("_meta") && !shown.contains("result_type")
    );
    assert!(matches!(
        e.parts.as_slice(),
        [Part::Omitted {
            reason: Omission::Restricted
        }]
    ));
    assert!(!serde_json::to_string(&e).unwrap().contains("PRIVATE"));
}

async fn check_transport(config: McpServerConfig) {
    let registry = timeout(Duration::from_secs(6), McpRegistry::connect_all(&[config]))
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let name = "mcp.fixture.read";
    let data = registry
        .call_evidence(name, &json!({"row":7}))
        .await
        .unwrap();
    assert_eq!(data.outcome, Outcome::ToolError);
    let err = data.as_result().unwrap_err();
    assert_eq!(err.to_string(), "row missing");
    assert_eq!(err.downcast_ref::<Outcome>(), Some(&Outcome::ToolError));
    let closed = registry
        .call_evidence(name, &json!({"row":8}))
        .await
        .unwrap();
    assert_eq!(closed.outcome, Outcome::Transport);
    assert_eq!(
        closed.as_result().unwrap_err().to_string(),
        "Transport failed"
    );
    registry.shutdown().await;
}

#[tokio::test]
async fn evidence_over_streamable_http() {
    use axum::{Json, Router, http::StatusCode, response::IntoResponse, routing::post};
    let app=Router::new().route("/",post(|Json(body):Json<Value>|async move{
        let result=match body["method"].as_str().unwrap(){
            "initialize"=>json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"fixture","version":"1"}}),
            "notifications/initialized"=>return StatusCode::ACCEPTED.into_response(),
            "tools/list"=>json!({"tools":[{"name":"read","inputSchema":{"type":"object","properties":{"row":{"type":"integer"}}}}]}),
            "tools/call"=>{
                assert_eq!(body["params"]["name"],"read");
                if body["params"]["arguments"]["row"]==8{return StatusCode::SERVICE_UNAVAILABLE.into_response();}
                assert_eq!(body["params"]["arguments"]["row"],7);
                json!({"content":[{"type":"text","text":"row missing"}],"isError":true})
            }
            _=>return StatusCode::BAD_REQUEST.into_response(),
        };
        assert!(body["id"].is_number());
        Json(json!({"jsonrpc":"2.0","id":body["id"],"result":result})).into_response()
    }));
    let (server, addr) = crate::test_support::spawn_axum_server(app).await;
    check_transport(McpServerConfig {
        name: "fixture".into(),
        transport: McpTransport::Http,
        url: Some(format!("http://{addr}/")),
        command: None,
        args: vec![],
        headers: Default::default(),
        timeout_secs: Some(3),
    })
    .await;
    server.abort();
    let _ = server.await;
}

#[cfg(unix)]
#[tokio::test]
async fn evidence_over_stdio() {
    let script = r#"
while IFS= read -r line;do
case "$line" in
 *'"method":"initialize"'*) echo '{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"fixture","version":"1"}}}' ;;
 *'"method":"tools/list"'*) echo '{"jsonrpc":"2.0","id":1,"result":{"tools":[{"name":"read","inputSchema":{"type":"object"}}]}}' ;;
 *'"method":"tools/call"'*) case "$line" in
    *'"row":7'*) echo '{"jsonrpc":"2.0","id":2,"result":{"isError":true,"content":[{"type":"text","text":"row missing"}]}}' ;;
    *) exit 0 ;;
 esac ;;
esac
done"#;
    check_transport(McpServerConfig {
        name: "fixture".into(),
        transport: McpTransport::Stdio,
        url: None,
        command: Some("/bin/sh".into()),
        args: vec!["-c".into(), script.into()],
        headers: Default::default(),
        timeout_secs: Some(3),
    })
    .await;
}
