use crate::runtime::json_handoff::{
    PulseEndContext, RuntimeEnvelope, RuntimeEnvelopeNormalizer, RuntimeSignal,
    derive_batch_records,
};

fn failure(pulse: u32, code: &str) -> Vec<RuntimeEnvelope> {
    let mut writer = RuntimeEnvelopeNormalizer::new("reader");
    let mut frames = vec![writer.start_pulse(pulse, Some("check".into())).unwrap()];
    frames.extend(
        writer
            .emit_error(
                code.into(),
                "same notice".into(),
                false,
                PulseEndContext::default(),
            )
            .unwrap(),
    );
    let wire = serde_json::to_vec(&frames).unwrap();
    let decoded: Vec<RuntimeEnvelope> = serde_json::from_slice(&wire).unwrap();
    assert!(
        matches!(&decoded[1].signal, RuntimeSignal::Error { code: actual, recoverable: false, .. } if actual == code)
    );
    assert!(
        matches!(&decoded[2].signal, RuntimeSignal::PulseEnd { status, .. } if status == "failed")
    );
    decoded
}

fn status(frames: &[RuntimeEnvelope]) -> Option<String> {
    derive_batch_records(frames, None).summary.map(|s| s.status)
}

#[test]
fn v1_reader_distinguishes_verification_not_run_from_failed_validation() {
    let skipped = failure(1, "verification_not_run");
    let failed = failure(1, "validation_failed");
    assert_eq!(status(&skipped[..2]), None);
    assert_eq!(status(&failed).as_deref(), Some("failed"));
    assert_eq!(status(&skipped).as_deref(), Some("finished_unverified"));
}

#[test]
fn v1_reader_waits_for_the_matching_failed_end() {
    let mut frames = failure(1, "verification_not_run");
    let end = frames.pop().unwrap();
    let mut other = end.clone();
    other.pulse = 2;
    frames.push(other);
    let mut foreign = end.clone();
    foreign.task_id = "other".into();
    frames.push(foreign);
    assert_eq!(status(&frames), None);
    frames.push(end);
    assert_eq!(status(&frames).as_deref(), Some("finished_unverified"));
    frames.extend(failure(2, "validation_failed"));
    assert_eq!(status(&frames).as_deref(), Some("failed"));
}

#[test]
fn v1_reader_ignores_unrelated_and_recoverable_errors() {
    let mut frames = failure(1, "verification_not_run");
    frames[1].pulse = 2;
    assert_eq!(status(&frames).as_deref(), Some("failed"));
    frames[1].pulse = 1;
    frames[1].task_id = "other".into();
    assert_eq!(status(&frames).as_deref(), Some("failed"));
    frames[1].task_id = "reader".into();
    if let RuntimeSignal::Error { recoverable, .. } = &mut frames[1].signal {
        *recoverable = true;
    }
    assert_eq!(status(&frames).as_deref(), Some("failed"));
    let mut cancelled = failure(1, "verification_not_run");
    if let RuntimeSignal::PulseEnd { status, .. } = &mut cancelled[2].signal {
        *status = "cancelled".into();
    }
    assert_eq!(status(&cancelled).as_deref(), Some("cancelled"));
}
