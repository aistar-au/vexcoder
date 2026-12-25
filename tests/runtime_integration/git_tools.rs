//! The Git tools through the local API on both protocols: allowed, denied and refused.
use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_git_pulse() {
    use std::{fs, process::Command};
    use vexcoder::runtime::RuntimeSignal;
    let tmp = tempfile::tempdir().unwrap();
    let output = std::env::var_os("GIT_CASE_OUTPUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| tmp.path().to_owned());
    for (protocol, label) in [
        (Protocol::ChatCompat, "chat"),
        (Protocol::MessagesV1, "messages"),
    ] {
        for allow in [true, false] {
            let mut steps = vec![];
            let requests = [
                ("s", "git_status", json!({"short":true,"path":"a.txt"})),
                ("d", "git_diff", json!({"path":"a.txt"})),
                ("l", "git_log", json!({"max_count":1})),
                ("r", "git_show", json!({"revision":"HEAD"})),
                ("a", "git_add", json!({"path":"a.txt"})),
                ("i", "git_diff", json!({"cached":true,"path":"a.txt"})),
                ("c", "git_commit", json!({"message":"fixture edit"})),
            ];
            for (id, n, args) in &requests {
                steps.push(calls(vec![(id, n, args.to_string())]));
            }
            let plan = script(steps);
            let w = surfaces::Workspace::new(protocol, &plan).await;
            let root = w.dir.path();
            let git = |args: &[&str]| {
                let o = Command::new("git")
                    .args(args)
                    .current_dir(root)
                    .output()
                    .unwrap();
                assert!(o.status.success(), "{args:?}");
                String::from_utf8(o.stdout).unwrap().trim_end().to_owned()
            };
            for (k, v) in [
                ("user.name", "Fixture"),
                ("user.email", "test@example.invalid"),
                ("commit.gpgSign", "false"),
                ("core.hooksPath", "/dev/null"),
            ] {
                git(&["config", k, v]);
            }
            fs::write(root.join("a.txt"), "before\n").unwrap();
            git(&["add", "a.txt"]);
            git(&["commit", "-qm", "base"]);
            let base = git(&["rev-parse", "HEAD"]);
            fs::write(root.join("a.txt"), "after\n").unwrap();
            let api = api::Api::start(w.program()).await;
            let mut approvals = 0;
            let seen = async |e: &vexcoder::runtime::RuntimeEnvelope| {
                if matches!(e.signal, RuntimeSignal::ApprovalRequest { .. }) {
                    approvals += 1;
                    api.decide(e, allow).await;
                }
            };
            let events=api.pulse("Inspect a.txt with native Git tools, stage it, inspect the index and commit it as fixture edit.",surfaces::LIMIT,seen).await;
            let run = w.finish(events);
            let replies = told(run.requests.last().unwrap());
            let file = output.join(format!("{label}-{allow}.json"));
            fs::write(file,json!({"requests":run.requests,"events":run.envelopes,"approvals":approvals,"results":replies}).to_string()).unwrap();
            assert_eq!(run.requests.len(), 8, "{label} {allow} {replies:?}");
            assert_eq!(replies.len(), 7);
            let signals: Vec<_> = run.envelopes.iter().map(|e| &e.signal).collect();
            let starts: Vec<_> = signals
                .iter()
                .filter_map(|s| match s {
                    RuntimeSignal::ToolCallStarted {
                        tool_call_id,
                        tool_name,
                        ..
                    } => Some((tool_call_id, tool_name)),
                    _ => None,
                })
                .collect();
            assert_eq!(starts.len(), 7);
            for ((id, name), ((_, expected, _), (got, _))) in
                starts.iter().zip(requests.iter().zip(&replies))
            {
                assert_eq!(*id, got);
                assert_eq!(name.as_str(), *expected);
                let denied = !allow && matches!(*expected, "git_add" | "git_commit");
                let complete=signals.iter().filter(|s|matches!(s,RuntimeSignal::ToolCallCompleted{tool_call_id,..} if tool_call_id==*id)).count();
                let cancelled=signals.iter().filter(|s|matches!(s,RuntimeSignal::ToolCallStatusUpdated{tool_call_id,status:Cancelled} if tool_call_id==*id)).count();
                assert_eq!((complete, cancelled), if denied { (0, 1) } else { (1, 0) });
            }
            assert!(
                replies[1].1.contains("+after")
                    && replies[2].1.contains("base")
                    && replies[3].1.contains("base"),
                "{replies:?}"
            );
            assert!(approvals >= 2, "{label} {allow} {approvals} {replies:?}");
            if allow {
                assert_eq!(git(&["rev-parse", "HEAD^"]), base);
                assert_eq!(git(&["log", "-1", "--format=%B"]), "fixture edit");
                assert_eq!(git(&["show", "HEAD:a.txt"]), "after");
                assert!(replies[5].1.contains("+after"));
                assert_eq!(
                    git(&["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"]),
                    "a.txt"
                );
            } else {
                assert_eq!(git(&["rev-parse", "HEAD"]), base);
                assert_eq!(git(&["diff", "--cached", "--name-only"]), "");
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_git_refuses_invalid_cursor_then_recovers() {
    use vexcoder::runtime::RuntimeSignal;
    for protocol in Protocol::BOTH {
        let bad = json!({"cursor":"not-a-cursor"});
        let steps = vec![
            calls(vec![("p1", "git_output", bad.to_string())]),
            calls(vec![(
                "p2",
                "git_status",
                json!({"short":true}).to_string(),
            )]),
        ];
        let run = api::local_api(protocol, &script(steps)).await;
        assert_eq!(ends(&run), [Error, Complete]);
        let answers = told(&run.requests[1]);
        assert_eq!(answers.len(), 1);
        assert!(
            answers[0].1.contains("git_output did not run"),
            "{answers:?}"
        );
        assert!(
            !run.envelopes
                .iter()
                .any(|e| matches!(&e.signal, RuntimeSignal::ApprovalRequest { .. }))
        );
        assert!(!run.envelopes.iter().any(|e|matches!(&e.signal, RuntimeSignal::ToolCallStatusUpdated{status: ToolStatus::Executing,tool_call_id} if tool_call_id==&answers[0].0)));
        let tools = run.requests[0]["tools"].as_array().unwrap();
        for (name, valid, invalid) in [
            (
                "git_status",
                json!({"short":false}),
                json!({"short":"false"}),
            ),
            ("git_diff", json!({"cached":true}), json!({"cached":1})),
            (
                "git_log",
                json!({"max_count":1.0}),
                json!({"max_count":101}),
            ),
            (
                "git_show",
                json!({"revision":"HEAD~1"}),
                json!({"revision":7}),
            ),
            ("git_add", json!({"path":"-a.txt"}), json!({"path":7})),
            (
                "git_commit",
                json!({"message":"one"}),
                json!({"message":false}),
            ),
            (
                "git_output",
                json!({"cursor":"tx_0123456789abcdef0123456789abcdef:123"}),
                bad,
            ),
        ] {
            let schema = tools
                .iter()
                .find_map(|t| {
                    if t["name"] == name {
                        Some(&t["input_schema"])
                    } else if t["function"]["name"] == name {
                        Some(&t["function"]["parameters"])
                    } else {
                        None
                    }
                })
                .unwrap();
            let validator = jsonschema::validator_for(schema).unwrap();
            assert!(validator.is_valid(&valid), "{protocol:?} {name}");
            assert!(!validator.is_valid(&invalid), "{protocol:?} {name}");
        }
    }
}
