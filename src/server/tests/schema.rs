mod delivery;
mod plan_03_call_schemas;
mod plan_03_wire;
use super::*;
use crate::app::ModelProtocol;
use crate::runtime::json_handoff::{RuntimeEnvelope, RuntimeRequest, RuntimeSignal};
use axum::response::IntoResponse;
use serde_json::json;
use std::collections::BTreeSet;

#[tokio::test]
async fn served_envelope_matches_serialized_signals() {
    use crate::app::runtime_tokio::{net::TcpListener, spawn};
    let ordered = plan_03_wire::ordered();
    let decisions = plan_03_wire::decisions(&ordered);
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let workspace = tempfile::tempdir().unwrap();
    let mut config = Config::default_for_tui();
    config.working_dir = workspace.path().into();
    config.model_url = format!("{url}/model");
    config.model_protocol = ModelProtocol::ChatCompat;
    let client = || {
        crate::net::http_client::default_client_builder(false)
            .no_proxy()
            .timeout(std::time::Duration::from_secs(15))
    };
    #[cfg(unix)]
    let (socket_client, socket_server) = {
        let path = workspace.path().join("v1.sock");
        let socket = super::super::socket::bind_unix_listener(&path).unwrap();
        let app = build_router(config.clone());
        let server = spawn(async move { axum::serve(socket, app).await.unwrap() });
        (client().unix_socket(path), server)
    };
    let router = build_router(config).route("/model/v1/chat/completions", axum::routing::post(|| async {
        ([(CONTENT_TYPE, "text/event-stream")],
         "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"},\"finish_reason\":null}]}\n\ndata: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n")
    }));
    let server = spawn(super::super::http::serve_plain_listener(
        listener,
        router,
        tokio_util::sync::CancellationToken::new(),
    ));
    let requests = [
        RuntimeRequest::SubmitInput {
            request_id: "r1".into(),
            task_id: Some("live-task".into()),
            input: "hello".into(),
        },
        RuntimeRequest::Interrupt {
            request_id: "r2".into(),
            task_id: "live-task".into(),
        },
        RuntimeRequest::ApproveCapability {
            request_id: "r3".into(),
            task_id: "live-task".into(),
            capability: "read-file".into(),
            scope: "once".into(),
        },
        RuntimeRequest::DenyCapability {
            request_id: "r4".into(),
            task_id: "live-task".into(),
            capability: "read-file".into(),
        },
    ];
    let mut samples = Vec::new();
    for (builder, origin) in [
        (client(), url.as_str()),
        #[cfg(unix)]
        (socket_client, "http://localhost"),
    ] {
        let client = builder.build().unwrap();
        let bundle: Value = client
            .get(format!("{origin}/v1/schema"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(bundle["version"], 1);
        assert_eq!(
            bundle["request_schema"],
            serde_json::from_str::<Value>(include_str!("../../../schemas/runtime_request_v1.json"))
                .unwrap()
        );
        let response = client
            .post(format!("{origin}/v1/pulses"))
            .json(&requests[0])
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(response.headers()[CONTENT_TYPE], "text/event-stream");
        let live = decode_sse(&response.text().await.unwrap());

        assert_eq!(live[0]["signal"]["type"], "pulse_start");
        let text = live
            .iter()
            .filter_map(|v| v["signal"]["delta"].as_str())
            .collect::<String>();
        assert_eq!(text, "ok", "{live:?}");
        assert_eq!(
            live.last().unwrap()["signal"]["type"],
            "pulse_end",
            "{live:?}"
        );
        assert_eq!(
            live.last().unwrap()["signal"]["status"],
            "completed",
            "{live:?}"
        );
        for (index, frame) in live.iter().enumerate() {
            crate::wire::validate(frame).unwrap();
            assert_eq!(frame["task_id"], "live-task");
            assert_eq!(frame["pulse"], 1);
            assert_eq!(frame["seq"], index + 1);
            assert_eq!(frame["frame_id"], format!("evt:live-task:1:{}", index + 1));
            if let Some(parent) = frame.get("parent_frame_id") {
                assert!(
                    live[..index]
                        .iter()
                        .any(|prior| prior["frame_id"] == *parent)
                );
            }
        }
        samples.push((bundle, live));
    }
    server.abort();
    #[cfg(unix)]
    socket_server.abort();
    let (bundle, live) = samples.remove(0);
    #[cfg(unix)]
    assert_eq!(samples[0].0, bundle);
    let schema = &bundle["envelope_schema"];
    assert_eq!(
        *schema,
        serde_json::from_str::<Value>(include_str!("../../../schemas/runtime_envelope_v1.json"))
            .unwrap()
    );
    use crate::local_api::{LocalApiMode, LocalApiTaskShared};
    let (tx, rx) = crate::local_api::delivery::channel();
    let mut task = LocalApiTaskShared::new("schema-task".into(), tx, Arc::default(), 1024);
    // The full variant inventory contains independent shape examples,
    // including one result without a start. Ordered streams have their own test.
    task.examples = task.run.normalizer.output.take();
    task.run.normalizer =
        crate::runtime::json_handoff::RuntimeEnvelopeNormalizer::new("schema-task");
    let start = task.run.normalizer.start_pulse(1, None).unwrap();
    LocalApiMode::finish_publication(&mut task, Ok(vec![start.clone()]));
    let id = "tx_1_9a2f";
    let time = "2026-04-25T02:20:30Z";
    let usage = json!({"input":3,"output":2,"estimated":false,"cache_creation_input":1,"cache_read_input":2});
    for input in [
        json!({"type":"transcript_line","line":"line"}),
        json!({"type":"transcript_block_start","index":0,"block":{"type":"final_text","content":""}}),
        json!({"type":"transcript_block_delta","index":0,"delta":"text"}),
        json!({"type":"transcript_block_phase_updated","index":0,"phase":"final","streaming":false}),
        json!({"type":"transcript_block_complete","index":0}),
        json!({"type":"tool_call_started","tool_call_id":id,"tool_name":"read_file","arguments":{},"status":"pending","started_at":time}),
        json!({"type":"tool_call_status_updated","tool_call_id":id,"status":"executing"}),
        json!({"type":"tool_call_arguments_delta","tool_call_id":id,"delta":"{}","status":"executing","arguments":{}}),
        json!({"type":"tool_call_arguments_delta","tool_call_id":id,"delta":"{","status":"executing"}),
        json!({"type":"tool_call_completed","tool_call_id":id,"status":"complete","completed_at":time,"output":"ok"}),
        json!({"type":"tool_call_failed","tool_call_id":"tx_2_abcd","status":"error","completed_at":time,"output":"unavailable"}),
        json!({"type":"approval_request","capability":"read-file","scope":"once"}),
        json!({"type":"approval_resolved","capability":"read-file","scope":"once","approved":false}),
        json!({"type":"validation_result","passed":true,"outputs":[]}),
        json!({"type":"server_metadata","metadata":{"choice_index":0}}),
        json!({"type":"usage_updated","usage":usage}),
        json!({"type":"error","code":"unavailable","message":"retry","recoverable":true}),
        json!({"type":"max_turns_reached","max_turns":2}),
        json!({"type":"pulse_end","status":"completed","usage":usage,"changed_files":[]}),
    ] {
        let signal: RuntimeSignal = serde_json::from_value(input).unwrap();
        let mut frame = task.run.normalizer.emit_signal(signal).unwrap();
        frame.request_id = Some("request-a".into());
        frame.parent_frame_id = Some(start.frame_id.clone());
        LocalApiMode::finish_publication(&mut task, Ok(vec![frame]));
    }
    drop(task);
    let sse = super::super::sse::runtime_sse_response(rx, std::time::Duration::from_secs(15))
        .into_response();
    let bytes = to_bytes(sse.into_body(), 1 << 20).await.unwrap();
    let frames = decode_sse(std::str::from_utf8(&bytes).unwrap());
    assert_eq!(frames.len(), 20);
    let mut invalid = vec![];
    for (k, v) in [
        ("version", json!(2)),
        ("emitted_at", json!("bad-date")),
        (
            "signal",
            json!({"type":"history_removed","before":2,"after":1}),
        ),
    ] {
        let mut row = frames[0].clone();
        row[k] = v;
        invalid.push(row);
    }
    let mut extended = ordered[4].clone();
    extended["signal"]["tool_call_id"] = json!(format!("tx_{}", "a".repeat(32)));
    invalid.push(extended);
    for row in &invalid {
        assert!(crate::wire::validate(row).is_err());
    }
    for row in &ordered {
        crate::wire::validate(row).unwrap();
    }
    for request in &requests {
        let mut v = serde_json::to_value(request).unwrap();
        assert!(crate::wire::REQUEST.is_valid(&v));
        v["request_id"] = json!("");
        assert!(!crate::wire::REQUEST.is_valid(&v));
    }
    if let Some(path) = std::env::var_os("VEX_SCHEMA_SAMPLE") {
        std::fs::write(
            path,
            serde_json::to_vec(&json!({
                "schema":schema,"frames":frames,"ordered":ordered,"decisions":decisions,
                "invalid":invalid,"live":live,"requests":requests,"request_schema":bundle["request_schema"]
            })).unwrap(),
        )
        .unwrap();
    }
    let mut names = BTreeSet::new();
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame["task_id"], "schema-task");
        assert_eq!(frame["pulse"], 1);
        assert_eq!(frame["seq"], index + 1);
        assert_eq!(
            frame["frame_id"],
            format!("evt:schema-task:1:{}", index + 1)
        );
        if index > 0 {
            assert_eq!(frame["parent_frame_id"], start.frame_id);
        }
        assert!(frame["source"].is_string());
        crate::wire::validate(frame).unwrap();
        names.insert(frame["signal"]["type"].as_str().unwrap());
    }
    assert_eq!(names.len(), 19);
    let advertised = schema["$defs"]["RuntimeSignal"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|variant| variant["properties"]["type"]["const"].as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(names, advertised);
    assert!(
        schema["required"]
            .as_array()
            .unwrap()
            .contains(&json!("pulse"))
    );
}

pub(super) fn decode_sse(body: &str) -> Vec<Value> {
    body.lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

#[test]
fn runtime_schema_matches_types() {
    check_schema::<RuntimeEnvelope>("runtime_envelope_v1.json");
    check_schema::<RuntimeRequest>("runtime_request_v1.json");
}

fn check_schema<T: schemars::JsonSchema>(filename: &str) {
    let schema = schemars::generate::SchemaSettings::draft2020_12()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<T>();
    let generated = format!("{}\n", serde_json::to_string_pretty(&schema).unwrap());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("schemas")
        .join(filename);
    if std::env::var("UPDATE_RUNTIME_SCHEMA").as_deref() == Ok("1") {
        assert!(
            std::env::var_os("CI").is_none(),
            "schema updates disabled in CI"
        );
        std::fs::write(&path, &generated).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        generated,
        "{filename} drifted. Regenerate with UPDATE_RUNTIME_SCHEMA=1 cargo test --lib runtime_schema_matches_types"
    );
}
pub(super) mod projections;

mod repository_wire;
