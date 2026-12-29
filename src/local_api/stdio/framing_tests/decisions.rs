use super::*;

pub(super) fn check(submit: Value, params: Value) {
    let denied = json!({"type":"deny_capability","task_id":"t","request_id":"grant","capability":"write-file"});
    for scope in [Value::Null, json!("once"), json!("session")] {
        let mut decision = denied.clone();
        decision["scope"] = scope;
        rejected(
            pending(),
            request(decision).to_string().as_bytes(),
            Some(params.clone()),
        );
    }
    let mut grant = denied.clone();
    grant["type"] = json!("approve_capability");
    grant["scope"] = json!("once");
    let missing = fault(
        json!("rpc"),
        -32004,
        "No pending approval",
        "no_pending_approval",
    );
    for (key, value) in [
        ("request_id", "frame"),
        ("task_id", "other"),
        ("capability", "run-command"),
        ("scope", "session"),
    ] {
        let mut wrong = grant.clone();
        wrong[key] = json!(value);
        rejected(
            pending(),
            request(wrong).to_string().as_bytes(),
            Some(missing.clone()),
        );
    }
    for decision in [denied.clone(), grant.clone()] {
        let mut p = pending();
        let frame = format!("{}\n", request(decision));
        p.feed(frame.as_bytes());
        p.feed(frame.as_bytes());
        assert_eq!(p.effects, ["consume"]);
        assert_eq!(
            p.replies,
            [
                json!({"jsonrpc":"2.0","id":"rpc","result":{"ok":true}}),
                missing.clone()
            ]
        );
    }
    let mut alias = submit.clone();
    alias["task_id"] = json!("T");
    rejected(
        pending(),
        request(alias).to_string().as_bytes(),
        Some(params.clone()),
    );
    let stop = json!({"type":"interrupt","task_id":"t","request_id":"stop"});
    for (p, body, code, message, reason) in [
        (
            pending(),
            submit.clone(),
            -32002,
            "Task already active",
            "task_already_active",
        ),
        (
            Pipe::default(),
            stop,
            -32003,
            "Task not found",
            "task_not_found",
        ),
        (
            Pipe::default(),
            denied,
            -32004,
            "No pending approval",
            "no_pending_approval",
        ),
        (
            Pipe {
                dropped: true,
                ..pending()
            },
            grant,
            -32005,
            "Approval consumer unavailable",
            "approval_consumer_unavailable",
        ),
        (
            Pipe {
                unavailable: true,
                ..Default::default()
            },
            submit.clone(),
            -32006,
            "Task unavailable",
            "task_unavailable",
        ),
        (
            Pipe {
                internal: true,
                ..Default::default()
            },
            submit,
            -32603,
            "Internal error",
            "internal_error",
        ),
    ] {
        rejected(
            p,
            request(body).to_string().as_bytes(),
            Some(fault(json!("rpc"), code, message, reason)),
        );
    }
}
