use super::*;

const VALID: &[u8] = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"runtime/request\",\"params\":{\"request_id\":\"r\",\"type\":\"submit_input\",\"task_id\":\"t\",\"input\":\"é\\n中\"}}\r\n".as_bytes();

fn fault(id: Value, code: i32, message: &str, reason: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message,"data":{"reason":reason}}})
}

fn ok() -> Value {
    json!({"jsonrpc":"2.0","id":1,"result":{"ok":true,"task_id":"t"}})
}

#[test]
fn stdio_507_frame_boundaries() {
    let active = fault(
        json!(1),
        -32002,
        "Task already active",
        "task_already_active",
    );
    let two = VALID.repeat(2);
    for split in 0..=two.len() {
        let mut p = Pipe::default();
        p.feed(&two[..split]);
        p.feed(&two[split..]);
        assert_eq!(p.replies, [ok(), active.clone()], "split {split}");
        assert_eq!(p.effects, ["register"]);
        assert_eq!(p.eof(), None);
    }
    let mut p = Pipe::default();
    p.feed(&VALID.repeat(3));
    assert_eq!(p.replies, [ok(), active.clone(), active]);
    let over = fault(Value::Null, -32001, "Frame too large", "frame_too_large");
    for size in [LIMIT - 1, LIMIT, LIMIT + 1] {
        let mut bytes = VALID[..VALID.len() - 2].to_vec();
        bytes.resize(size - 1, b' ');
        bytes.extend_from_slice(b"\r\n");
        let mut p = Pipe::default();
        p.feed(&bytes);
        assert_eq!(p.replies, [if size > LIMIT { over.clone() } else { ok() }]);
        assert_eq!(p.effects.len(), usize::from(size <= LIMIT));
    }
    let mut uneven = Pipe::default();
    for _ in 0..130 {
        uneven.feed(&[b' '; 1000]);
    }
    uneven.feed(&[b' '; 1072]);
    assert!(
        uneven.record.capacity() <= LIMIT,
        "{}",
        uneven.record.capacity()
    );
    let mut p = Pipe::default();
    for _ in 0..1024 {
        p.feed(&[b'x'; 8192]);
        assert!(p.record.capacity() <= LIMIT);
    }
    assert!(p.discarded);
    assert!(p.effects.is_empty());
    assert_eq!(p.replies.as_slice(), std::slice::from_ref(&over));
    p.feed(&[b"\n", VALID].concat());
    assert_eq!(p.replies, [over, ok()]);
    assert_eq!(p.effects, ["register"]);
    for size in [3, LIMIT + 1] {
        let mut p = Pipe::default();
        p.feed(&vec![b' '; size]);
        assert_eq!(p.eof(), (size <= LIMIT).then_some("truncated_frame"));
        assert_eq!(p.eof(), None);
        assert!(p.effects.is_empty());
    }
}

fn request(params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":"rpc","method":"runtime/request","params":params})
}

fn rejected(mut pipe: Pipe, bytes: &[u8], expected: Option<Value>) {
    let active = pipe.active.clone();
    let issued = pipe.issued;
    pipe.feed(bytes);
    pipe.feed(b"\n");
    assert_eq!(pipe.replies, expected.into_iter().collect::<Vec<_>>());
    assert_eq!(pipe.active, active);
    assert_eq!(pipe.issued, issued);
    assert!(pipe.effects.is_empty());
}

fn invalid(input: Value, expected: Value) {
    rejected(
        Pipe::default(),
        input.to_string().as_bytes(),
        Some(expected),
    );
}

fn pending() -> Pipe {
    Pipe {
        active: Some("t".into()),
        issued: true,
        ..Default::default()
    }
}

#[test]
fn stdio_507_strict_calls() {
    let parse = fault(Value::Null, -32700, "Parse error", "invalid_json");
    let deep = format!("{}0{}", "[".repeat(150), "]".repeat(150));
    for raw in [
        b"".as_slice(),
        b"  ",
        b"{",
        b"{}{}",
        b"\xff",
        b"\xef\xbb\xbf{}",
        deep.as_bytes(),
    ] {
        rejected(pending(), raw, Some(parse.clone()));
    }
    for raw in [
        r#"{"id":1,"\u0069d":2}"#,
        r#"{"jsonrpc":"2.0","id":"x","params":{"b":2,"\u0062":2}}"#,
    ] {
        rejected(
            pending(),
            raw.as_bytes(),
            Some(fault(
                Value::Null,
                -32600,
                "Invalid Request",
                "duplicate_json_key",
            )),
        );
    }
    let bad = fault(Value::Null, -32600, "Invalid Request", "invalid_request");
    let params = fault(json!("rpc"), -32602, "Invalid params", "invalid_request");
    let method = fault(json!("rpc"), -32601, "Method not found", "method_not_found");
    let submit = json!({"type":"submit_input","request_id":"r","task_id":"t","input":"hello"});
    for value in [
        json!([]),
        json!(1),
        json!({"choices":[]}),
        json!({"jsonrpc":"2.0","method":""}),
    ] {
        invalid(value, bad.clone());
    }
    for (field, value) in [
        ("jsonrpc", json!("1.0")),
        ("other", json!(1)),
        ("method", json!(true)),
    ] {
        let mut call = request(submit.clone());
        call[field] = value;
        invalid(call, bad.clone());
    }
    for id in [
        Value::Null,
        json!(true),
        json!([]),
        json!({}),
        json!(""),
        json!("é".repeat(65)),
        json!(1.0),
        json!(-9007199254740992_i64),
        json!(9007199254740992_i64),
    ] {
        let mut call = request(submit.clone());
        call["id"] = id;
        invalid(call, bad.clone());
    }
    rejected(
        pending(),
        br#"{"jsonrpc":"2.0","method":"runtime/request","id":1e1}"#,
        Some(bad),
    );
    for name in ["runtime/envelope", "read_file", "unknown"] {
        let mut call = request(submit.clone());
        call["method"] = json!(name);
        invalid(call.clone(), method.clone());
        call.as_object_mut().unwrap().remove("id");
        rejected(pending(), call.to_string().as_bytes(), None);
    }
    for payload in [submit.clone(), json!([]), Value::Null] {
        let note = json!({"jsonrpc":"2.0","method":"runtime/request","params":payload});
        rejected(Pipe::default(), note.to_string().as_bytes(), None);
    }
    for payload in [
        json!({"choices":[]}),
        json!({"payload":submit}),
        json!([submit]),
        json!({"type":"interrupt","request_id":"r"}),
        json!("{}"),
        Value::Null,
    ] {
        invalid(request(payload), params.clone());
    }
    for task in [
        "",
        "../t",
        "a.b",
        "-a",
        "CON",
        "nul",
        "Lpt1",
        "é",
        &"a".repeat(65),
    ] {
        let mut call = request(submit.clone());
        call["params"]["task_id"] = json!(task);
        invalid(call, params.clone());
    }
    for token in ["", "r\t", &"é".repeat(65)] {
        let mut call = request(submit.clone());
        call["params"]["request_id"] = json!(token);
        invalid(call, params.clone());
    }
    for id in [
        json!(0),
        json!(-9007199254740991_i64),
        json!(9007199254740991_i64),
        json!("é".repeat(64)),
    ] {
        let mut call = request(submit.clone());
        call["id"] = id.clone();
        let mut p = Pipe::default();
        p.feed(format!("{call}\n").as_bytes());
        let mut expected = ok();
        expected["id"] = id;
        assert_eq!(p.replies, [expected]);
        assert_eq!(p.effects, ["register"]);
    }
    for omit in [true, false] {
        let mut call = request(submit.clone());
        call["params"]["task_id"] = Value::Null;
        if omit {
            call["params"].as_object_mut().unwrap().remove("task_id");
        }
        let mut p = Pipe::default();
        p.feed(format!("{call}\n").as_bytes());
        let id = p.active.unwrap();
        let key = uuid::Uuid::parse_str(id.strip_prefix("task-").unwrap()).unwrap();
        assert_eq!(key.get_version_num(), 4);
        assert_eq!(id, format!("task-{key}"));
        assert_eq!(
            p.replies,
            [json!({"jsonrpc":"2.0","id":"rpc","result":{"ok":true,"task_id":id}})]
        );
    }
    decisions::check(submit, params);
}

mod decisions;
