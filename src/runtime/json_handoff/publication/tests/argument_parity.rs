use super::*;
use crate::runtime::{delivery, task_run::TaskRun};

#[test]
fn empty_call_leaves_room_for_the_next_call_and_large_arguments() {
    let mut w = TaskRun::local("probe".into()).normalizer;
    w.start_pulse(1, None).unwrap();
    let entries = w.delta_accumulator().unwrap().snapshot();
    update(&mut w, call(0, "a", "list_files", json!({})));
    update(&mut w, UiUpdate::StreamBlockComplete { index: 0 });
    let large = json!({"path":"b".repeat(42_000)});
    let frames = update(&mut w, call(1, "b", "read_file", large.clone()));
    let mut wire = String::new();
    for frame in &frames {
        if let RuntimeSignal::ToolCallArgumentsDelta { delta, .. } = &frame.signal {
            wire.push_str(delta);
        }
    }
    assert_eq!(wire.len(), 42_011);
    assert_eq!(wire, large.to_string());
    assert_eq!(w.pending_tool_calls["b"].arguments, large);
    let map = entries.lock().unwrap();
    let second = map.get("tx_2_0001").expect("second call admitted");
    assert_eq!(second.partial_args, wire);
}

#[test]
fn local_and_served_writers_reject_the_same_malformed_continuation() {
    let mut local = TaskRun::local("probe".into()).normalizer;
    let (output, _receiver) = delivery::channel();
    let peers = Arc::new(DeltaAccumulator::new(1024));
    let mut served = TaskRun::new("probe".into(), peers, output).normalizer;
    for w in [&mut served, &mut local] {
        w.start_pulse(1, None).unwrap();
        update(w, call(0, "a", "read_file", json!({})));
        let fragment = |delta: &str| UiUpdate::StreamBlockDelta {
            index: 0,
            delta: delta.into(),
        };
        let prefix = update(w, fragment("{"));
        assert!(matches!(
            prefix[0].signal,
            RuntimeSignal::ToolCallArgumentsDelta {
                invalid_json: false,
                arguments: None,
                ..
            }
        ));
        let seq = w.next_seq;
        assert_eq!(
            w.publish_update(fragment("}}")),
            Err(OrderError::Correlation)
        );
        assert_eq!(w.next_seq, seq);
    }
}
