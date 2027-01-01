use super::*;
use crate::local_api::declared_rename;
use std::fs;
mod recovery;
mod sequence;

// A client that accepts the last edit finishes immediately. A refusal can
// use the existing retry allowance. In either case all tool calls must run.
async fn through_finish(
    root: &Path,
    api: ModelProtocol,
    task: String,
    mut replies: Vec<String>,
) -> (Vec<Value>, Vec<Value>) {
    let count = replies.len();
    replies.extend([done(api), done(api), done(api)]);
    let mut config = Config::default_for_tui();
    config.working_dir = root.into();
    config.api_client.read_profile.context_tokens = Some(4096);
    config.api_client.read_profile.targeted = true;
    config.model_profile.max_tokens = 512;
    let (requests, frames) = scripted_config(config, api, task, replies, count..=count + 3).await;
    let signals: Vec<_> = frames.into_iter().map(|mut f| f["signal"].take()).collect();
    assert_eq!(
        signals
            .iter()
            .filter(|s| s["type"] == "tool_call_started")
            .count(),
        count
    );
    assert!(!signals.iter().any(|s| s["type"] == "max_turns_reached"));
    (requests, signals)
}

const TRACES: &str =
    include_str!("../../../../tests/fixtures/runtime_contract/ordered-readbacks.json");

// task-edit/1/tx_3_0001, client 31b69645, fixture f99afb64.
// Both traces start with the same search, read and edit. Reuse the original
// source lines for that edit. The fixture records both manifest digests.
#[tokio::test]
async fn no_ordered_readbacks_in_42_recorded_exchanges_cannot_pass() {
    let guard = crate::test_support::ENV_LOCK.lock().await;
    let _restore = crate::test_support::EnvRestore::capture(&guard, "VEX_MAX_TOOL_ROUNDS");
    guard.set_var("VEX_MAX_TOOL_ROUNDS", "40");
    let traces: Value = serde_json::from_str(TRACES).unwrap();
    let files = crate::server::tests::repairs::fixtures().await;
    let path = "src/tools/scan.rs";
    let old = files
        .scan_source
        .lines()
        .skip(299)
        .take(8)
        .collect::<Vec<_>>()
        .join("\n");
    let new = old.replace("open", "unfinished");
    for api in APIS {
        for (trace, count) in [("A", 22), ("C", 20)] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            declared_rename(root);
            fs::create_dir_all(root.join("src/tools/operator")).unwrap();
            fs::write(root.join(path), &files.scan_source).unwrap();
            fs::write(root.join("src/tools/pages.rs"), &files.pages_source).unwrap();
            fs::write(
                root.join("src/tools/operator/patch.rs"),
                &files.patch_source,
            )
            .unwrap();
            let mut replies = vec![
                tool_reply(
                    api,
                    "tx_1_0001",
                    "search_files",
                    json!({"path":path,"query":"fn size"}),
                ),
                tool_reply(
                    api,
                    "tx_2_0001",
                    "read_file",
                    json!({"path":path,"offset":290,"limit":30}),
                ),
                tool_reply(
                    api,
                    "tx_3_0001",
                    "edit_file",
                    json!({"path":path,"old_str":old,"new_str":new}),
                ),
            ];
            for item in traces[trace]["after_first_edit"].as_array().unwrap() {
                let id = item["id"].as_str().unwrap();
                assert_eq!(id, format!("tx_{}_0001", replies.len() + 1));
                replies.push(tool_reply(
                    api,
                    id,
                    item["tool"].as_str().unwrap(),
                    item["arguments"].clone(),
                ));
            }
            assert_eq!(replies.len(), count);
            let (requests, signals) =
                through_finish(root, api, traces["task"].as_str().unwrap().into(), replies).await;
            assert_eq!(
                signals.last().unwrap()["status"],
                "failed",
                "{api:?} {trace}"
            );

            assert_eq!(
                signals
                    .iter()
                    .filter(|s| s["type"] == "approval_request")
                    .count(),
                1
            );
            assert!(signals.iter().any(|s| s["code"] == "verification_failed"));
            let output = signals
                .iter()
                .find(|s| s["type"] == "tool_call_completed" && s["tool_call_id"] == "tx_3_0001")
                .unwrap()["output"]
                .as_str()
                .unwrap();
            assert_eq!(output.matches("read_file").count(), 1, "{output}");
            assert!(
                output.contains("line_ends") && !output.contains("seen_before"),
                "{output}"
            );
            let advice = requests[3].to_string();
            assert!(
                advice.contains("read_file")
                    && advice.contains("offset 300")
                    && advice.contains("limit 8")
            );
            assert_eq!(
                fs::read_to_string(root.join(path)).unwrap(),
                files.scan_source.replacen(&old, &new, 1)
            );
            assert_eq!(
                fs::read_to_string(root.join("src/tools/pages.rs")).unwrap(),
                files.pages_source
            );
            assert_eq!(
                fs::read_to_string(root.join("src/tools/operator/patch.rs")).unwrap(),
                files.patch_source
            );
            assert!(!signals.iter().any(|s| s["type"] == "validation_result"));
            assert!(!root.join("checks").exists());
        }
    }
}

const START: &str = "fn f(){\n    let a=0;\n    use_it(a);\n}\nfn g(){let later=1;}\n";
const FIRST: &str = "fn f(){\n    let b=0;\n    use_it(b);\n}\nfn g(){let later=1;}\n";

fn three(root: &Path) -> String {
    sequence::compatible(root, false).replace("[task]", "[task]\nreadback='between_steps'")
}

fn read(api: ModelProtocol, id: &str, path: &str, offset: usize, limit: usize) -> String {
    tool_reply(
        api,
        id,
        "read_file",
        json!({"path":path,"offset":offset,"limit":limit}),
    )
}

fn change(api: ModelProtocol, id: &str, path: &str, before: &str, after: &str) -> String {
    tool_reply(
        api,
        id,
        "edit_file",
        json!({"path":path,"old_str":before,"new_str":after}),
    )
}

#[tokio::test]
async fn partial_edits_and_paged_reads_advance_in_declaration_order() {
    let guard = crate::test_support::ENV_LOCK.lock().await;
    let _restore = crate::test_support::EnvRestore::capture(&guard, "VEX_MAX_TOOL_ROUNDS");
    guard.set_var("VEX_MAX_TOOL_ROUNDS", "40");
    for api in APIS {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let task = three(root);
        let last = |id| change(api, id, "a.rs", "later=1", "last=1");
        let next = |id| change(api, id, "other.rs", "item=1", "value=1");
        let replies = vec![
            read(api, "before", "a.rs", 1, 5),
            tool_reply(
                api,
                "combined",
                "apply_patch",
                json!({"path":"a.rs","content":FIRST.replace("later","last")}),
            ),
            change(api, "partial", "a.rs", "a=0", "b=0"),
            next("too_early"),
            change(api, "rest", "a.rs", "use_it(a)", "use_it(b)"),
            last("same_file"),
            read(api, "wrong", "other.rs", 1, 1),
            next("wrong_path"),
            read(api, "part", "a.rs", 2, 1),
            next("one_line"),
            read(api, "rest_of_page", "a.rs", 3, 1),
            last("skip"),
            next("second"),
            read(api, "verify", "other.rs", 1, 1),
            last("third"),
        ];
        let (_, signals) = run(root, api, task, replies).await;
        assert_eq!(signals.last().unwrap()["status"], "completed");
        let refusals = signals
            .iter()
            .filter(|s| s["type"] == "tool_call_failed")
            .map(|s| s["tool_call_id"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            refusals,
            [
                "tx_2_0001",
                "tx_4_0001",
                "tx_6_0001",
                "tx_8_0001",
                "tx_10_0001",
                "tx_12_0001"
            ]
        );
        assert_eq!(
            fs::read_to_string(root.join("a.rs")).unwrap(),
            FIRST.replace("later", "last")
        );
        assert_eq!(
            fs::read_to_string(root.join("other.rs")).unwrap(),
            "fn f(){let value=1;}\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("checks")).unwrap().trim(),
            "checked"
        );
    }
}

#[tokio::test]
async fn exact_file_and_early_finish_do_not_replace_a_required_final_read() {
    for api in APIS {
        for verify in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let task = declared_rename(root).replace("[task]", "[task]\nreadback='each_step'");
            let mut replies = vec![
                tool_reply(
                    api,
                    "exact",
                    "apply_patch",
                    json!({"path":"a.rs","content":EXACT}),
                ),
                done(api),
            ];
            if verify {
                replies.extend([read(api, "verified", "a.rs", 1, 1), done(api)]);
            } else {
                replies.extend([done(api), done(api)]);
            }
            let (requests, signals) = run(root, api, task, replies).await;
            assert!(user_text(&requests[2]).contains("offset 1"));
            assert_eq!(
                signals.last().unwrap()["status"],
                if verify { "completed" } else { "failed" }
            );
            assert_eq!(root.join("checks").exists(), verify);
        }
    }
}
