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
