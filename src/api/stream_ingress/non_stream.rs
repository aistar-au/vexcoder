use super::{PreparedRequest, protocol_name, retry_local_connect_errors};
use crate::api::client::{map_api_request_error, map_api_status_error};
use crate::api::logging::{debug_payload_enabled, emit_log_value};
use crate::api::stream::provider::ProviderStreamItem;
use crate::api::stream::{ChatCompatPayload, IngressPayload, StreamParser, strict_json};
use crate::runtime::backend::SignalStream;
use crate::runtime::{ModelProtocol, RuntimeEnvelope};
use anyhow::{Context, Result, bail};
use futures::stream;
use serde_json::{Value, json};
use std::time::Instant;

pub(super) async fn create_non_stream_fallback_stream(
    http: reqwest::Client,
    request: PreparedRequest,
    protocol: ModelProtocol,
    request_id: &str,
    fallback_reason: &'static str,
) -> Result<SignalStream> {
    let request_url = request.url.as_str();
    let fallback_start = Instant::now();
    let request_url_for_logs = crate::runtime::rewrite_url_for_logs(request_url);
    let is_local_endpoint = crate::util::is_local_endpoint_url(request_url);
    tracing::info!(
        target: "vex::http",
        request_id = %request_id,
        url = %request_url_for_logs,
        fallback_reason = fallback_reason,
        protocol = ?protocol,
        local_endpoint = is_local_endpoint,
        "issuing non-streaming fallback request"
    );
    if debug_payload_enabled() {
        emit_log_value(&json!({
            "operation": "api.non_stream_fallback_request",
            "request_id": request_id,
            "url": request_url_for_logs,
            "protocol": protocol_name(protocol),
            "fallback_reason": fallback_reason,
            "local_endpoint": is_local_endpoint,
        }));
    }

    let request_future =
        retry_local_connect_errors(request_url, request_id, "non_stream_fallback", || {
            let send = request.send(&http);
            async move {
                let response = send.await?;
                let status = response.status();
                let retry_after = response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned);
                let body = response.bytes().await?;
                Ok((status, retry_after, body))
            }
        });

    let (status, retry_after, body) = request_future
        .await
        .map_err(|error| map_api_request_error(error, request_url))?;

    let latency_ms = fallback_start.elapsed().as_millis() as u64;

    tracing::info!(
        target: "vex::http",
        request_id = %request_id,
        url = %request_url_for_logs,
        status = status.as_u16(),
        fallback_reason = fallback_reason,
        latency_ms,
        body_bytes = body.len(),
        retry_after = retry_after.as_deref().unwrap_or("none"),
        "received non-streaming fallback response"
    );
    if debug_payload_enabled() {
        emit_log_value(&json!({
            "operation": "api.non_stream_fallback_response",
            "request_id": request_id,
            "url": request_url_for_logs,
            "protocol": protocol_name(protocol),
            "fallback_reason": fallback_reason,
            "status": status.as_u16(),
            "latency_ms": latency_ms,
            "body_bytes": body.len(),
            "retry_after": retry_after,
        }));
    }

    if !status.is_success() {
        return Err(map_api_status_error(
            status,
            &String::from_utf8_lossy(&body),
            request_url,
            retry_after.as_deref(),
        ));
    }

    let envelopes = normalize_non_stream_response(
        protocol,
        std::str::from_utf8(&body)?,
        request_id,
        &request_url_for_logs,
    )
    .with_context(|| {
        format!(
            "failed to normalize non-streaming fallback response from '{}'",
            request_url_for_logs
        )
    })?;

    Ok(Box::pin(stream::iter(envelopes.into_iter().map(Ok))))
}

fn normalize_non_stream_response(
    protocol: ModelProtocol,
    body: &str,
    request_id: &str,
    request_url_for_logs: &str,
) -> Result<Vec<RuntimeEnvelope>> {
    tracing::debug!(
        target: "vex::protocol",
        request_id = %request_id,
        protocol = ?protocol,
        response_bytes = body.len(),
        "normalizing non-streaming fallback response"
    );
    let mut response = strict_json::transport(body).context("response body was not valid JSON")?;
    if strict_json::claims_envelope(&response) || response.get("error").is_some() {
        bail!("expected a provider completion");
    }
    log_non_stream_response_shape(protocol, &response, request_id, request_url_for_logs);
    let mut parser = StreamParser::for_provider();
    let mut envelopes = Vec::new();

    // The fallback has no SSE frames. Send the same typed events directly
    // through the adapter, without encoding and parsing arguments again.
    match protocol {
        ModelProtocol::MessagesV1 => {
            let mut accept = |item| -> Result<()> {
                envelopes.extend(
                    parser.adapt_protocol_payload(IngressPayload::Provider(Box::new(item)))?,
                );
                Ok(())
            };
            let blocks = match response.get_mut("content").map(Value::take) {
                Some(Value::Array(blocks)) => blocks,
                Some(Value::String(text)) => vec![json!({"type":"text","text":text})],
                _ => bail!("expected completion content"),
            };
            let fields = response
                .as_object_mut()
                .context("invalid messages completion")?;
            fields
                .entry("id")
                .or_insert_with(|| json!("nonstream-message"));
            fields.entry("role").or_insert_with(|| json!("assistant"));
            fields.entry("model").or_insert_with(|| json!("unknown"));
            let delta = serde_json::from_value(json!({
                "stop_reason":response["stop_reason"],
                "stop_sequence":response["stop_sequence"],
                "refusal":response["refusal"],
            }))?;
            accept(ProviderStreamItem::MessageStart {
                message: serde_json::from_value(response)?,
            })?;
            for (index, content_block) in blocks.into_iter().enumerate() {
                accept(ProviderStreamItem::ContentBlockStart {
                    index,
                    content_block,
                })?;
                accept(ProviderStreamItem::ContentBlockStop { index })?;
            }
            accept(ProviderStreamItem::MessageDelta { delta, usage: None })?;
            accept(ProviderStreamItem::MessageStop)?;
        }
        ModelProtocol::ChatCompat => {
            let choices = response
                .get_mut("choices")
                .and_then(Value::as_array_mut)
                .context("chat-compat fallback response missing choices array")?;
            let [choice] = choices.as_mut_slice() else {
                bail!("expected exactly one completion choice");
            };
            let mut message = choice
                .get_mut("message")
                .map(Value::take)
                .filter(Value::is_object)
                .context("expected a completion message")?;
            if let Some(calls) = message.get_mut("tool_calls").and_then(Value::as_array_mut) {
                for (index, call) in calls.iter_mut().enumerate() {
                    let fields = call.as_object_mut().context("expected tool call object")?;
                    if fields
                        .insert("index".into(), json!(index))
                        .is_some_and(|n| n != index)
                    {
                        bail!("completion call index conflicts with array order");
                    }
                }
            }
            choice["delta"] = message;
            let chunk = serde_json::from_value(response)?;
            envelopes.extend(parser.adapt_protocol_payload(IngressPayload::ChatCompat(
                ChatCompatPayload::Chunk(Box::new(chunk)),
            ))?);
        }
    }

    envelopes.extend(parser.finish()?);
    tracing::debug!(
        target: "vex::protocol",
        request_id = %request_id,
        protocol = ?protocol,
        envelope_count = envelopes.len(),
        "completed non-streaming fallback normalization"
    );
    Ok(envelopes)
}

fn reason_label(value: &Value) -> &str {
    match value.as_str() {
        Some(
            reason @ ("stop" | "end_turn" | "tool_use" | "tool_calls" | "max_tokens" | "length"
            | "stop_sequence" | "content_filter" | "refusal" | "pause_turn"
            | "function_call"),
        ) => reason,
        None => "none",
        _ => "other",
    }
}

fn messages_shape(response: &Value) -> Value {
    let mut text = 0;
    let mut empty = 0;
    let mut tools = 0;
    let mut objects = 0;
    let mut other = 0;
    let content = &response["content"];
    let mut count = 0;
    let mut observe = |s: &str| if s.is_empty() { empty += 1 } else { text += 1 };
    if let Some(s) = content.as_str() {
        count = 1;
        observe(s);
    }
    for block in content.as_array().into_iter().flatten() {
        count += 1;
        match block["type"].as_str() {
            Some("text") => {
                if let Some(s) = block["text"].as_str() {
                    observe(s);
                }
            }
            Some("tool_use") => {
                tools += 1;
                match block.get("input") {
                    Some(Value::Object(_)) => objects += 1,
                    Some(_) => other += 1,
                    None => {}
                }
            }
            _ => {}
        }
    }
    json!({
        "content_block_count": count,
        "text_block_count": text,
        "empty_text_block_count": empty,
        "tool_use_count":tools,
        "tool_use_input_object_count": objects,
        "tool_use_input_non_object_count":other,
        "stop_reason": reason_label(&response["stop_reason"])
    })
}

fn chat_shape(response: &Value) -> Value {
    let choices = response["choices"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let mut text = 0;
    let mut reasoning = 0;
    let mut only = 0;
    let mut nulls = 0;
    let mut empty = 0;
    let mut missing = 0;
    let mut strings = 0;
    let mut objects = 0;
    let mut arrays = 0;
    let mut scalars = 0;
    let mut absent = 0;
    for message in choices.iter().filter_map(|c| c.get("message")) {
        let visible = message["content"].as_str().is_some_and(|s| !s.is_empty());
        let private = message
            .get("reasoning_content")
            .or_else(|| message.get("thinking"))
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        text += usize::from(visible);
        reasoning += usize::from(private);
        match message.get("content") {
            None => missing += 1,
            Some(Value::Null) => nulls += 1,
            Some(Value::String(s)) if s.is_empty() => empty += 1,
            _ => {}
        }
        if let Some(calls) = message["tool_calls"].as_array() {
            only += usize::from(!visible && !private && !calls.is_empty());
            for call in calls {
                match call["function"].get("arguments") {
                    Some(Value::String(_)) => strings += 1,
                    Some(Value::Object(_)) => objects += 1,
                    Some(Value::Array(_)) => arrays += 1,
                    Some(_) => scalars += 1,
                    None => absent += 1,
                }
            }
        }
    }
    json!({
        "choice_count": choices.len(),
        "text_choice_count": text,
        "reasoning_choice_count": reasoning,
        "tool_call_count":strings + objects + arrays + scalars + absent,
        "tool_argument_string_count": strings,
        "tool_argument_object_count":objects,
        "tool_argument_array_count": arrays,
        "tool_argument_scalar_count": scalars,
        "tool_argument_missing_count":absent,
        "null_content_choice_count": nulls,
        "empty_content_choice_count": empty,
        "missing_content_choice_count":missing,
        "tool_only_choice_count": only,
        "first_finish_reason":reason_label(&response["choices"][0]["finish_reason"])
    })
}

fn log_non_stream_response_shape(
    protocol: ModelProtocol,
    response: &Value,
    request_id: &str,
    request_url_for_logs: &str,
) {
    if !debug_payload_enabled() && !tracing::enabled!(target:"vex::protocol", tracing::Level::DEBUG)
    {
        return;
    }
    let mut shape = match protocol {
        ModelProtocol::MessagesV1 => messages_shape(response),
        ModelProtocol::ChatCompat => chat_shape(response),
    };
    tracing::debug!(target:"vex::protocol", %request_id,protocol=protocol_name(protocol),%shape,
        "inspected non-stream fallback payload shape");
    if debug_payload_enabled() {
        shape["operation"] = "api.non_stream_fallback_shape".into();
        shape["protocol"] = protocol_name(protocol).into();
        shape["request_id"] = request_id.into();
        shape["url"] = request_url_for_logs.into();
        emit_log_value(&shape);
    }
}

#[cfg(test)]
fn inject_synthetic_signal(
    parser: &mut StreamParser,
    envelopes: &mut Vec<RuntimeEnvelope>,
    frame_kind: &str,
    payload: Value,
) -> Result<()> {
    let payload = serde_json::to_string(&payload)?;
    envelopes.extend(parser.process_sse_frame(frame_kind, &payload)?);
    Ok(())
}

#[cfg(test)]
#[test]
fn non_stream_refusal_is_visible_without_becoming_a_tool() {
    let response = json!({"id":"r","model":"small","choices":[{"message":{"content":null,"refusal":"<tool_call>"},"finish_reason":"content_filter"}]});
    let events = normalize_non_stream_response(
        ModelProtocol::ChatCompat,
        &response.to_string(),
        "req",
        "local",
    )
    .unwrap();
    use crate::runtime::RuntimeSignal;
    assert!(
        events.iter().any(
            |e| matches!(&e.signal,RuntimeSignal::TranscriptLine{line} if line=="<tool_call>")
        )
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.signal, RuntimeSignal::ToolCallStarted { .. }))
    );
}

#[cfg(test)]
#[test]
fn evidence_tests_stream_and_fallback_agree_on_result() {
    let blocks = json!([{"type":"server_tool_use","id":"svc-1","name":"web_search","input":{}},{"type":"web_search_tool_result","tool_use_id":"svc-1","content":[{"id":"cite-1","url":"https://example.org"}]}]);
    let response = json!({"id":"m","model":"fixture","role":"assistant","content":blocks,"stop_reason":"end_turn"});
    let fallback = normalize_non_stream_response(
        ModelProtocol::MessagesV1,
        &response.to_string(),
        "req",
        "fixture",
    )
    .unwrap();
    let mut parser = StreamParser::new();
    let mut streamed = Vec::new();
    inject_synthetic_signal(&mut parser,&mut streamed,"message_start",json!({"type":"message_start","message":{"id":"m","model":"fixture","role":"assistant","content":[]}})).unwrap();
    for (index, block) in blocks.as_array().unwrap().iter().enumerate() {
        inject_synthetic_signal(
            &mut parser,
            &mut streamed,
            "content_block_start",
            json!({"type":"content_block_start","index":index,"content_block":block}),
        )
        .unwrap();
        inject_synthetic_signal(
            &mut parser,
            &mut streamed,
            "content_block_stop",
            json!({"type":"content_block_stop","index":index}),
        )
        .unwrap();
    }
    let results = |events: Vec<RuntimeEnvelope>| {
        events
            .into_iter()
            .filter_map(|e| {
                let value = serde_json::to_value(e.signal).unwrap();
                (value["type"] == "tool_call_completed").then(|| value["evidence"].clone())
            })
            .collect::<Vec<_>>()
    };
    let (left, right) = (results(streamed), results(fallback));
    assert_eq!((left.len(), right.len()), (1, 1));
    assert_eq!(left, right);
    assert!(left[0].to_string().contains("cite-1"));
}

#[cfg(test)]
#[path = "tests/fallback_calls.rs"]
mod fallback_calls;

#[cfg(test)]
#[path = "tests/parity.rs"]
mod parity;
