use super::*;

#[test]
fn plan_08_budget_result_limits_keep_the_two_ends_and_separate_memory() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join(".vex/state");
    let mut store = ResultStore::default();
    let text = format!("start{}end", "🦀".repeat(ONE / 2));
    for n in 1..=16 {
        store
            .save(
                &state,
                "bounded",
                &n.to_string(),
                "search_files",
                &serde_json::Value::Null,
                &text,
            )
            .unwrap();
    }
    let index = load(&state, "bounded").unwrap();
    assert_eq!(index.len(), 16);
    let dir = folder(&state, "bounded").unwrap();
    let mut total = 0;
    for item in &index {
        let contents = fs::read_to_string(dir.join(item.number.to_string())).unwrap();
        assert!(contents.starts_with("start"));
        assert!(contents.ends_with("end"));
        assert!(contents.contains("omitted"));
        assert!(contents.len() <= ONE);
        assert_eq!(item.bytes, text.len());
        total += contents.len();
    }
    assert!(total <= DISK && total > MEMORY);
    assert_eq!(store.resident.len(), 4);
    assert_eq!(store.resident.front().unwrap().0, 13);
}

#[cfg(unix)]
#[test]
fn a_link_cannot_redirect_results_to_a_different_task() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join(".vex/state");
    let outside = tmp.path().join("other");
    fs::create_dir_all(&state).unwrap();
    fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, state.join("linked.run")).unwrap();
    assert!(
        ResultStore::default()
            .save(
                &state,
                "linked",
                "1",
                "search_files",
                &serde_json::Value::Null,
                "private"
            )
            .is_err()
    );
    assert!(outside.read_dir().unwrap().next().is_none());
}

#[test]
fn result_receipts_separate_original_and_retained_digests() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join(".vex/state");
    let original = "x".repeat(ONE + 100);
    ResultStore::default()
        .save(
            &state,
            "bounded",
            "call",
            "search_files",
            &serde_json::Value::Null,
            &original,
        )
        .unwrap();
    let index = serde_json::to_value(load(&state, "bounded").unwrap()).unwrap();
    let bytes = fs::read(folder(&state, "bounded").unwrap().join("1")).unwrap();
    assert_eq!(
        index[0]["sha256"],
        format!("{:x}", Sha256::digest(original))
    );
    assert_eq!(
        index[0]["retained_sha256"],
        format!("{:x}", Sha256::digest(&bytes))
    );
    assert_eq!(index[0]["retained_bytes"], bytes.len());
}
