mod non_stream;

use crate::api::attempt::{Attempt, Attempts};
use crate::api::client::{map_api_request_error, map_api_status_error};
use crate::api::stream::StreamParser;
use crate::runtime::backend::SignalStream;
use crate::runtime::{ModelProtocol, RuntimeEnvelope, RuntimeSignal, TokenUsageEnvelope};
use anyhow::Result;
use backoff::ExponentialBackoffBuilder;
use backoff::backoff::Backoff;
use bytes::Bytes;
use futures::{StreamExt, stream};
use std::collections::VecDeque;
use std::future::Future;
use std::time::{Duration, Instant};

#[cfg(test)]
const LOCAL_CONNECT_RETRY_MAX_ELAPSED: Duration = Duration::from_millis(250);
#[cfg(not(test))]
const LOCAL_CONNECT_RETRY_MAX_ELAPSED: Duration = Duration::from_secs(2);
const LOCAL_CONNECT_RETRY_INITIAL_INTERVAL: Duration = Duration::from_millis(100);
const LOCAL_CONNECT_RETRY_MAX_INTERVAL: Duration = Duration::from_millis(400);

type UpstreamByteStream =
    futures::stream::BoxStream<'static, std::result::Result<Bytes, anyhow::Error>>;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn open_signal_stream(
    http: reqwest::Client,
    request_url: &str,
    payload: &serde_json::Value,
    serialized_payload: String,
    headers: &reqwest::header::HeaderMap,
    protocol: ModelProtocol,
    request_id: &str,
    attempts: &Attempts,
) -> Result<SignalStream> {
    let request_start = Instant::now();
    let is_local_endpoint = crate::util::is_local_endpoint_url(request_url);
    attempts.begin(Attempt {
        request_id: request_id.to_string(),
        protocol: protocol_name(protocol),
        local: is_local_endpoint,
        ..Attempt::default()
    });
    let (state, first_frame) = if is_local_endpoint {
        let response = send_streaming_request(
            http.clone(),
            request_url,
            serialized_payload.clone(),
            headers,
            request_id,
        )
        .await
        .inspect_err(|_| attempts.end("refused"))?;

        if !response_is_sse(&response) {
            tracing::warn!(
                target: "vex::http",
                request_id = %request_id,
                url = %crate::runtime::rewrite_url_for_logs(request_url),
                content_type = response
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or("missing"),
                "local streaming request returned a non-SSE response; retrying as non-streaming JSON"
            );
            return non_stream::create_non_stream_fallback_stream(
                http,
                request_url,
                payload,
                headers,
                protocol,
                request_id,
                "non_sse_streaming_response",
                attempts,
            )
            .await;
        }

        let mut state =
            build_signal_stream_state(response, request_url, request_id, protocol, request_start);
        state.attempts = attempts.clone();
        let mut first_frame = next_stream_item(&mut state).await?;
        // A local endpoint may close after only the message header. Keep the
        // original fallback in that case without losing identity on a live stream.
        if matches!(protocol, ModelProtocol::MessagesV1)
            && matches!(
                first_frame.as_ref().map(|e| &e.signal),
                Some(RuntimeSignal::PulseStart { .. })
            )
            && !state.pending.is_empty()
            && state.pending.iter().all(|item| {
                matches!(
                    item.signal,
                    RuntimeSignal::ServerMetadata { .. } | RuntimeSignal::UsageUpdated { .. }
                )
            })
        {
            // Only a header so far. Nothing was shown and nothing ran, so asking once more
            // without streaming is safe. Any text or call arrives here as `next` instead.
            let header = std::mem::take(&mut state.pending);
            match read_unobserved_item(&mut state).await? {
                None => first_frame = None,
                Some(next) if matches!(&next.signal, RuntimeSignal::Error { code, .. } if code == "incomplete_stream") =>
                {
                    first_frame = None;
                }
                Some(next) => {
                    state.pending.push_front(next);
                    for item in header.into_iter().rev() {
                        state.pending.push_front(item);
                    }
                }
            }
        }
        (state, first_frame)
    } else {
        let response = send_streaming_request(
            http.clone(),
            request_url,
            serialized_payload,
            headers,
            request_id,
        )
        .await
        .inspect_err(|_| attempts.end("refused"))?;
        let mut state =
            build_signal_stream_state(response, request_url, request_id, protocol, request_start);
        state.attempts = attempts.clone();
        let first_frame = next_stream_item(&mut state).await?;
        (state, first_frame)
    };

    if is_local_endpoint && first_frame.is_none() {
        tracing::warn!(
            target: "vex::http",
            request_id = %request_id,
            url = %crate::runtime::rewrite_url_for_logs(request_url),
            elapsed_ms = request_start.elapsed().as_millis() as u64,
            "local streaming request closed before the first SSE event; retrying as non-streaming JSON"
        );
        return non_stream::create_non_stream_fallback_stream(
            http,
            request_url,
            payload,
            headers,
            protocol,
            request_id,
            "no_initial_sse_frame",
            attempts,
        )
        .await;
    }

    let tail = stream::try_unfold(state, |mut state| async move {
        match next_stream_item(&mut state).await {
            Ok(Some(envelope)) => Ok(Some((envelope, state))),
            Ok(None) => Ok(None),
            Err(error) => Err(error),
        }
    });

    if let Some(first_frame) = first_frame {
        tracing::debug!(
            target: "vex::http",
            request_id = %request_id,
            url = %crate::runtime::rewrite_url_for_logs(request_url),
            protocol = ?protocol,
            elapsed_ms = request_start.elapsed().as_millis() as u64,
            "streaming response established"
        );
        Ok(Box::pin(stream::iter(vec![Ok(first_frame)]).chain(tail)))
    } else {
        Ok(Box::pin(tail))
    }
}

struct SignalStreamState {
    upstream: UpstreamByteStream,
    parser: StreamParser,
    pending: VecDeque<RuntimeEnvelope>,
    terminal_outcome: Option<&'static str>,
    request_url: String,
    request_id: String,
    protocol_name: &'static str,
    started_at: Instant,
    envelope_count: u64,
    tool_call_starts: u64,
    tool_call_completions: u64,
    tool_call_failures: u64,
    last_usage: Option<TokenUsageEnvelope>,
    final_status: Option<String>,
    summary_emitted: bool,
    attempts: Attempts,
}

fn build_signal_stream_state(
    response: reqwest::Response,
    request_url: &str,
    request_id: &str,
    protocol: ModelProtocol,
    request_start: Instant,
) -> SignalStreamState {
    SignalStreamState {
        upstream: response_to_upstream_bytes(response, request_url),
        parser: StreamParser::new(),
        pending: VecDeque::new(),
        terminal_outcome: None,
        request_url: request_url.to_string(),
        request_id: request_id.to_string(),
        protocol_name: protocol_name(protocol),
        started_at: request_start,
        envelope_count: 0,
        tool_call_starts: 0,
        tool_call_completions: 0,
        tool_call_failures: 0,
        last_usage: None,
        final_status: None,
        summary_emitted: false,
        attempts: Attempts::default(),
    }
}
fn finalize_pending_signals(state: &mut SignalStreamState) -> Option<RuntimeEnvelope> {
    state.pending.extend(state.parser.finish());
    state.pending.pop_front()
}

fn finish_stream(state: &mut SignalStreamState, outcome: &'static str) -> Option<RuntimeEnvelope> {
    state.terminal_outcome = Some(outcome);
    if let Some(envelope) = finalize_pending_signals(state) {
        return Some(envelope);
    }

    emit_stream_summary(state, outcome);
    None
}

fn observe_envelope(state: &mut SignalStreamState, envelope: &RuntimeEnvelope) {
    state.envelope_count += 1;
    match &envelope.signal {
        RuntimeSignal::ToolCallStarted { .. } => state.tool_call_starts += 1,
        RuntimeSignal::ToolCallCompleted { .. } => state.tool_call_completions += 1,
        RuntimeSignal::ToolCallFailed { .. } => state.tool_call_failures += 1,
        RuntimeSignal::UsageUpdated { usage } => state.last_usage = Some(usage.clone()),
        RuntimeSignal::PulseEnd { status, usage, .. } => {
            state.final_status = Some(status.clone());
            if let Some(usage) = usage {
                state.last_usage = Some(usage.clone());
            }
        }
        RuntimeSignal::Error { code, .. } => {
            state.final_status = Some(format!("error:{code}"));
        }
        _ => {}
    }
}

fn emit_stream_summary(state: &mut SignalStreamState, outcome: &'static str) {
    if state.summary_emitted {
        return;
    }
    state.summary_emitted = true;
    state.attempts.update(state.parser.counters());
    state.attempts.end(outcome);

    let usage = state.last_usage.as_ref();
    tracing::info!(
        target: "vex::http",
        request_id = %state.request_id,
        url = %crate::runtime::rewrite_url_for_logs(&state.request_url),
        protocol = state.protocol_name,
        outcome,
        elapsed_ms = state.started_at.elapsed().as_millis() as u64,
        envelope_count = state.envelope_count,
        tool_call_starts = state.tool_call_starts,
        tool_call_completions = state.tool_call_completions,
        tool_call_failures = state.tool_call_failures,
        final_status = state.final_status.as_deref().unwrap_or("unknown"),
        usage_input_tokens = usage.map(|usage| usage.input).unwrap_or_default(),
        usage_output_tokens = usage.map(|usage| usage.output).unwrap_or_default(),
        usage_estimated = usage.map(|usage| usage.estimated).unwrap_or(false),
        "stream lifecycle summary"
    );
}

fn protocol_name(protocol: ModelProtocol) -> &'static str {
    match protocol {
        ModelProtocol::MessagesV1 => "messages-v1",
        ModelProtocol::ChatCompat => "chat-compat",
    }
}

async fn next_stream_item(state: &mut SignalStreamState) -> Result<Option<RuntimeEnvelope>> {
    let next = read_unobserved_item(state).await?;
    if let Some(event) = &next {
        observe_envelope(state, event);
    }
    Ok(next)
}

async fn read_unobserved_item(state: &mut SignalStreamState) -> Result<Option<RuntimeEnvelope>> {
    loop {
        if let Some(envelope) = state.pending.pop_front() {
            return Ok(Some(envelope));
        }

        if let Some(outcome) = state.terminal_outcome {
            emit_stream_summary(state, outcome);
            return Ok(None);
        }

        let Some(item) = state.upstream.next().await else {
            return Ok(finish_stream(state, "stream_closed"));
        };

        match item {
            Ok(chunk) => {
                if chunk.is_empty() {
                    continue;
                }
                let parsed = match state.parser.process(&chunk) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        emit_stream_summary(state, "malformed");
                        return Err(error);
                    }
                };
                state.attempts.update(state.parser.counters());
                state.pending.extend(parsed);
                if state.parser.protocol_stream_terminated() {
                    state.pending.extend(state.parser.finish());
                    state.terminal_outcome = Some("protocol_done");
                }
            }
            Err(error) => {
                tracing::warn!(
                    target: "vex::http",
                    request_id = %state.request_id,
                    url = %crate::runtime::rewrite_url_for_logs(&state.request_url),
                    error = %error,
                    "streaming transport error"
                );
                emit_stream_summary(state, "transport_error");
                return Err(error);
            }
        }
    }
}

async fn read_error_body<S, E>(mut stream: S) -> String
where
    S: futures::Stream<Item = std::result::Result<Bytes, E>> + Unpin,
    E: std::fmt::Display,
{
    const MAX_ERROR_BODY_BYTES: usize = 16 * 1024;

    let mut body = Vec::new();
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(chunk) => {
                let remaining = MAX_ERROR_BODY_BYTES.saturating_sub(body.len());
                if remaining == 0 {
                    break;
                }
                let take = remaining.min(chunk.len());
                body.extend_from_slice(&chunk[..take]);
            }
            Err(error) => {
                if body.is_empty() {
                    return format!("<failed to read error body: {error}>");
                }
                break;
            }
        }
    }

    String::from_utf8_lossy(&body).into_owned()
}

async fn send_streaming_request(
    http: reqwest::Client,
    request_url: &str,
    serialized_payload: String,
    headers: &reqwest::header::HeaderMap,
    request_id: &str,
) -> Result<reqwest::Response> {
    let revised_request_url = crate::runtime::rewrite_url_for_logs(request_url);
    tracing::debug!(
        target: "vex::http",
        request_id = %request_id,
        method = "POST",
        url = %revised_request_url,
        "sending streaming request"
    );

    let response = retry_local_connect_errors(request_url, request_id, "streaming_request", || {
        let http = http.clone();
        let request_url = request_url.to_string();
        let headers = headers.clone();
        let serialized_payload = serialized_payload.clone();
        async move {
            let mut request = http.post(request_url).body(serialized_payload);
            for (name, value) in &headers {
                request = request.header(name, value);
            }
            request.send().await
        }
    })
    .await
    .map_err(|error| map_api_request_error(error, request_url))?;

    tracing::debug!(
        target: "vex::http",
        request_id = %request_id,
        url = %revised_request_url,
        status = response.status().as_u16(),
        "streaming request connected"
    );

    if !response.status().is_success() {
        let retry_after = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let status = response.status();
        let body = read_error_body(response.bytes_stream()).await;
        tracing::warn!(
            target: "vex::http",
            request_id = %request_id,
            url = %revised_request_url,
            status = status.as_u16(),
            body_bytes = body.len(),
            "streaming endpoint returned an unexpected response"
        );
        return Err(map_api_status_error(
            status,
            &body,
            request_url,
            retry_after.as_deref(),
        ));
    }

    Ok(response)
}

fn response_to_upstream_bytes(
    response: reqwest::Response,
    request_url: &str,
) -> UpstreamByteStream {
    let request_url = request_url.to_string();
    Box::pin(
        response
            .bytes_stream()
            .map(move |item| item.map_err(|error| map_api_request_error(error, &request_url))),
    )
}

fn response_is_sse(response: &reqwest::Response) -> bool {
    response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|content_type| content_type.contains("text/event-stream"))
        .unwrap_or(false)
}

fn local_connect_retry_backoff() -> backoff::ExponentialBackoff {
    let mut builder = ExponentialBackoffBuilder::new();
    builder
        .with_initial_interval(LOCAL_CONNECT_RETRY_INITIAL_INTERVAL)
        .with_randomization_factor(0.0)
        .with_multiplier(2.0)
        .with_max_interval(LOCAL_CONNECT_RETRY_MAX_INTERVAL)
        .with_max_elapsed_time(Some(LOCAL_CONNECT_RETRY_MAX_ELAPSED));
    builder.build()
}

fn next_local_connect_retry_delay(
    backoff: &mut backoff::ExponentialBackoff,
    attempt: u32,
) -> Option<Duration> {
    backoff.next_backoff().or({
        if attempt == 1 {
            Some(LOCAL_CONNECT_RETRY_INITIAL_INTERVAL)
        } else {
            None
        }
    })
}

fn should_retry_local_startup_error(error: &reqwest::Error) -> bool {
    error.status().is_none() && (error.is_connect() || error.is_timeout())
}

async fn retry_local_connect_errors<T, Op, Fut>(
    request_url: &str,
    request_id: &str,
    operation_name: &'static str,
    mut operation: Op,
) -> std::result::Result<T, reqwest::Error>
where
    Op: FnMut() -> Fut,
    Fut: Future<Output = std::result::Result<T, reqwest::Error>>,
{
    if !crate::util::is_local_endpoint_url(request_url) {
        return operation().await;
    }

    let rewritten_url = crate::runtime::rewrite_url_for_logs(request_url);
    let mut attempt = 0_u32;
    let mut backoff = local_connect_retry_backoff();

    loop {
        attempt += 1;
        tracing::debug!(
            target: "vex::http",
            request_id = %request_id,
            url = %rewritten_url,
            operation = operation_name,
            attempt,
            "sending local request attempt"
        );

        match operation().await {
            Ok(result) => {
                if attempt > 1 {
                    tracing::info!(
                        target: "vex::http",
                        request_id = %request_id,
                        url = %rewritten_url,
                        operation = operation_name,
                        attempts = attempt,
                        "local API endpoint became available after startup retries"
                    );
                }
                return Ok(result);
            }
            Err(error) if should_retry_local_startup_error(&error) => {
                let Some(delay) = next_local_connect_retry_delay(&mut backoff, attempt) else {
                    return Err(error);
                };
                let next_delay_ms = delay.as_millis() as u64;
                tracing::warn!(
                    target: "vex::http",
                    request_id = %request_id,
                    url = %rewritten_url,
                    operation = operation_name,
                    error = %error,
                    next_delay_ms,
                    "local API endpoint not ready; retrying startup request failure with backoff"
                );
                tokio::time::sleep(delay).await;
            }
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests;
