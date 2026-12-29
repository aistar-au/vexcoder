//! In-memory REF-05 decoder fixture. Only the test build includes this module.
use crate::wire::MAX_FRAME_BYTES as LIMIT;
use serde_json::{Value, json};
mod framing_tests;

#[derive(Default)]
struct Pipe {
    record: Vec<u8>,
    discarded: bool,
    replies: Vec<Value>,
    effects: Vec<&'static str>,
    active: Option<String>,
    issued: bool,
    unavailable: bool,
    internal: bool,
    dropped: bool,
}
use crate::api::stream::strict_json::parse_bytes;
use crate::runtime::json_handoff::RuntimeRequest;

fn label(value: &str) -> bool {
    let key = value.to_ascii_uppercase();
    (1..=64).contains(&value.len())
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        && !matches!(key.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !((key.starts_with("COM") || key.starts_with("LPT"))
            && key.len() == 4
            && matches!(key.as_bytes()[3], b'1'..=b'9'))
}

fn valid_id(id: &Value) -> bool {
    id.as_str().is_some_and(|s| (1..=128).contains(&s.len()))
        || id
            .as_i64()
            .is_some_and(|n| n.unsigned_abs() <= 9_007_199_254_740_991)
}

fn error(id: Value, code: i32, reason: &str) -> Value {
    let message = match code {
        -32001 => "Frame too large",
        -32700 => "Parse error",
        -32600 => "Invalid Request",
        -32601 => "Method not found",
        -32602 => "Invalid params",
        -32002 => "Task already active",
        -32003 => "Task not found",
        -32004 => "No pending approval",
        -32005 => "Approval consumer unavailable",
        -32006 => "Task unavailable",
        -32603 => "Internal error",
        _ => unreachable!(),
    };
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message,"data":{"reason":reason}}})
}

impl Pipe {
    fn feed(&mut self, input: &[u8]) {
        for piece in input.chunks(8192) {
            for block in piece.split_inclusive(|b| *b == b'\n') {
                let end = block.ends_with(b"\n");
                let bytes = block.strip_suffix(b"\n").unwrap_or(block);
                if !self.discarded {
                    if self
                        .record
                        .len()
                        .checked_add(bytes.len())
                        .is_some_and(|n| n <= LIMIT)
                    {
                        if self.record.capacity() == 0 {
                            self.record.reserve_exact(LIMIT);
                        }
                        self.record.extend_from_slice(bytes);
                    } else {
                        self.record.clear();
                        self.discarded = true;
                        self.replies
                            .push(error(Value::Null, -32001, "frame_too_large"));
                    }
                }
                if end {
                    if !self.discarded {
                        let mut raw = std::mem::take(&mut self.record);
                        if let Some(answer) = self.decode(raw.strip_suffix(b"\r").unwrap_or(&raw)) {
                            self.replies.push(answer);
                        }
                        raw.clear();
                        self.record = raw;
                    }
                    self.discarded = false;
                }
            }
        }
    }

    fn eof(&mut self) -> Option<&'static str> {
        let pending = !self.record.is_empty();
        self.record.clear();
        self.discarded = false;
        pending.then_some("truncated_frame")
    }

    fn decode(&mut self, bytes: &[u8]) -> Option<Value> {
        let value = match parse_bytes(bytes) {
            Ok(value) => value,
            Err(e) if e.is_data() => return Some(error(Value::Null, -32600, "duplicate_json_key")),
            Err(_) => return Some(error(Value::Null, -32700, "invalid_json")),
        };
        if value["jsonrpc"] != "2.0"
            || value["method"].as_str().is_none_or(str::is_empty)
            || value.get("id").is_some_and(|id| !valid_id(id))
            || value
                .as_object()?
                .keys()
                .any(|k| !matches!(k.as_str(), "jsonrpc" | "method" | "params" | "id"))
        {
            return Some(error(Value::Null, -32600, "invalid_request"));
        }
        let id = value.get("id")?.clone();
        if value["method"] != "runtime/request" {
            return Some(error(id, -32601, "method_not_found"));
        }
        let params = &value["params"];
        let task = params["task_id"].as_str();
        if !crate::wire::REQUEST.is_valid(params)
            || task.is_some_and(|s| {
                !label(s)
                    || self
                        .active
                        .as_ref()
                        .is_some_and(|a| a != s && a.eq_ignore_ascii_case(s))
            })
        {
            return Some(error(id, -32602, "invalid_request"));
        }
        let Ok(request) = serde_json::from_value::<RuntimeRequest>(params.clone()) else {
            return Some(error(id, -32602, "invalid_request"));
        };
        let token = request.request_id();
        if !(1..=128).contains(&token.len()) || token.chars().any(char::is_control) {
            return Some(error(id, -32602, "invalid_request"));
        }
        let result = match &request {
            RuntimeRequest::SubmitInput { task_id, .. } => {
                if self.active.is_some() {
                    return Some(error(id, -32002, "task_already_active"));
                }
                if self.unavailable {
                    return Some(error(id, -32006, "task_unavailable"));
                }
                if self.internal {
                    return Some(error(id, -32603, "internal_error"));
                }
                let name = task_id
                    .clone()
                    .unwrap_or_else(|| format!("task-{}", uuid::Uuid::new_v4()));
                self.effects.push("register");
                self.active = Some(name.clone());
                json!({"ok":true,"task_id":name})
            }
            RuntimeRequest::Interrupt { .. } => {
                if self.active.as_deref() != task {
                    return Some(error(id, -32003, "task_not_found"));
                }
                self.effects.push("cancel");
                self.issued = false;
                json!({"ok":true})
            }
            RuntimeRequest::ApproveCapability { capability, .. }
            | RuntimeRequest::DenyCapability { capability, .. } => {
                if !self.issued
                    || self.active.as_deref() != task
                    || token != "grant"
                    || capability != "write-file"
                    || matches!(&request,RuntimeRequest::ApproveCapability{scope,..} if scope!="once")
                {
                    return Some(error(id, -32004, "no_pending_approval"));
                }
                if self.dropped {
                    return Some(error(id, -32005, "approval_consumer_unavailable"));
                }
                self.issued = false;
                self.effects.push("consume");
                json!({"ok":true})
            }
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}
