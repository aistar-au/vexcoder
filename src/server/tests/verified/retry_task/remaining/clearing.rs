use super::*;
use crate::state::observations::Capture;

#[tokio::test]
async fn refused_edits_leave_the_read_pair_and_record_both_cuts() {
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = declared_rename(root);
        std::fs::write(root.join("a.rs"), SOURCE).unwrap();
        let capture = (api == ModelProtocol::MessagesV1).then(|| Capture::start(root));
        let (requests, signals) = run(
            root,
            api,
            task,
            vec![
                tool_reply(api, "seen", "read_file", json!({"path":"a.rs"})),
                edit(api, "bad1", "let a=4;", "let b=4;"),
                edit(api, "bad2", "let a=5;", "let b=5;"),
                edit(
                    api,
                    "finish",
                    "let a=0;\n    use_it(a);",
                    "let b=0;\n    use_it(b);",
                ),
            ],
        )
        .await;
        let records = capture.map(Capture::finish);
        for i in [2, 3] {
            if let Some(records) = &records {
                let record = &records[i];
                assert_eq!(
                    record.cut,
                    Some((record.before.len(), record.before.len() - 2))
                );
                assert!(
                    serde_json::to_string(&record.before)
                        .unwrap()
                        .contains("old_str was not found in a.rs.")
                );
            }
            assert!(!requests[i].to_string().contains("Nothing changed"));
            let m = requests[i]["messages"].as_array().unwrap();
            let (call, answer) = (&m[m.len() - 2], &m[m.len() - 1]);
            assert_eq!(call["role"], "assistant");
            if api == ModelProtocol::ChatCompat {
                assert_eq!(call["tool_calls"][0]["id"], "seen");
                assert_eq!(answer["tool_call_id"], "seen");
            } else {
                assert_eq!(call["content"][0]["id"], "seen");
                assert_eq!(answer["content"][0]["tool_use_id"], "seen");
            }
            let lines = if i == 2 {
                BOTH
            } else {
                BOTH.lines().next().unwrap()
            };
            let shown = result(&requests[i]);
            assert!(
                shown.ends_with(&format!("old_str was not found in a.rs.\n{SHORT}\n{lines}")),
                "{shown}"
            );
            assert_eq!(shown.matches(SHORT).count(), 1);
        }
        assert_eq!(signals.last().unwrap()["status"], "completed");
    }
}
