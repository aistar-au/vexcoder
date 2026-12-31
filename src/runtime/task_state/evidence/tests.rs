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
fn plan_08_budget_oldest_unprotected_result_expires_first() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join(".vex/state");
    let mut store = ResultStore::default();
    let body = "a".repeat(ONE);
    for n in 1..=16 {
        store
            .save(
                &state,
                "bounded",
                &n.to_string(),
                "search_files",
                &serde_json::Value::Null,
                &body,
            )
            .unwrap();
    }
    store.protected.insert("1".into());
    store
        .save(
            &state,
            "bounded",
            "17",
            "search_files",
            &serde_json::Value::Null,
            "one more",
        )
        .unwrap();
    let refs = load(&state, "bounded").unwrap();
    assert!(refs[0].kept && !refs[1].kept && refs[2].kept);
    let dir = folder(&state, "bounded").unwrap();
    assert!(dir.join("1").is_file() && !dir.join("2").exists());
    assert_eq!(fs::read_to_string(dir.join("17")).unwrap(), "one more");
}

#[test]
fn plan_08_budget_restart_verifies_the_retained_part_of_a_large_result() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join(".vex/state");
    let text = "a".repeat(ONE + 1);
    let args = serde_json::Value::Null;
    ResultStore::default()
        .save(&state, "limited", "call", "search_files", &args, &text)
        .unwrap();
    let item = load(&state, "limited").unwrap().remove(0);
    assert_eq!(item.sha256, format!("{:x}", Sha256::digest(&text)));
    assert!(
        page(&state, "limited", 1, 1, &args)
            .unwrap()
            .contains("aaa")
    );
    let file = folder(&state, "limited").unwrap().join("1");
    let mut bytes = fs::read(&file).unwrap();
    bytes[0] = b'b';
    fs::write(file, bytes).unwrap();
    let result = page(&state, "limited", 1, 1, &args);
    assert_eq!(
        result.err().map(|e| e.to_string()).as_deref(),
        Some("result_expired")
    );
}
