//! A long Git result reaches the model whole, page by page, from the saved result.
use super::*;

/// The call that reads on. A scripted model sees only the request: it knows neither the ID of the
/// result nor its length.
pub fn next_page(body: &serde_json::Value) -> Option<Step> {
    let (_, text) = told(body).pop()?;
    let first = text.lines().next()?;
    if let Some((_, next)) = first.split_once(", next ") {
        let (kind, value) = next.strip_suffix(')')?.split_once(' ')?;
        let args = match kind {
            "cursor" => json!({ "cursor": value }),
            _ => json!({ "path": "a.rs", "offset": value.parse::<u64>().ok()? }),
        };
        return Some(calls(vec![("page", "read_file", args.to_string())]));
    }
    let first = first.strip_prefix("Git page ")?;
    let (_, cursor) = first.split_once("git_output with cursor ")?;
    let args = json!({ "cursor": cursor });
    Some(calls(vec![("page", "git_output", args.to_string())]))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_git_long_result() {
    use std::{fs, process::Command};
    use vexcoder::runtime::RuntimeSignal;
    let dir = std::env::var_os("GIT_CASE_OUTPUT").map(std::path::PathBuf::from);
    for (protocol, label) in [
        (Protocol::ChatCompat, "chat"),
        (Protocol::MessagesV1, "messages"),
    ] {
        for (budget, lines) in [(2500, 321), (600, 56)] {
            let mut steps = vec![calls(vec![(
                "long",
                "git_diff",
                json!({"path":"a.txt"}).to_string(),
            )])];
            steps.extend(vec![Step::GitNext; 22]);
            let w = surfaces::Workspace::new(protocol, &script(steps)).await;
            let root = w.dir.path();
            let git = |args: &[&str]| {
                let o = Command::new("git")
                    .args(args)
                    .current_dir(root)
                    .output()
                    .unwrap();
                assert!(o.status.success());
                String::from_utf8(o.stdout)
                    .unwrap()
                    .trim_end_matches('\n')
                    .to_string()
            };
            fs::write(root.join("a.txt"), "base\n").unwrap();
            git(&["add", "a.txt"]);
            let source = (0..lines)
                .map(|i| format!("row-{i:03} αβγ this is a tracked change in the fixture\n"))
                .collect::<String>()
                + &"🦀".repeat(900);
            fs::write(root.join("a.txt"), source).unwrap();
            let expected = git(&["diff", "--", "a.txt"]);
            let mut command = w.program();
            if budget != 2500 {
                command.env("VEX_MAX_TOOL_RESULT_HISTORY_CHARS", budget.to_string());
            }
            let api = api::Api::start(command).await;
            let events = api
                .pulse(
                    "Read the entire git_diff for a.txt, following every cursor.",
                    surfaces::LIMIT,
                    async |e: &vexcoder::runtime::RuntimeEnvelope| {
                        if let RuntimeSignal::ToolCallCompleted {
                            tool_name: Some(n), ..
                        } = &e.signal
                            && n == "git_diff"
                        {
                            fs::write(root.join("a.txt"), "changed after the first call\n")
                                .unwrap();
                        }
                    },
                )
                .await;
            let run = w.finish(events);
            let pages: Vec<_> = run
                .requests
                .iter()
                .skip(1)
                .map(|request| told(request).pop().expect("result in next request"))
                .collect();
            let returned: Vec<_> = run
                .envelopes
                .iter()
                .filter_map(|e| match &e.signal {
                    RuntimeSignal::ToolCallCompleted {
                        tool_call_id,
                        tool_name,
                        output,
                        ..
                    } => Some((tool_call_id, tool_name.as_deref(), output)),
                    _ => None,
                })
                .collect();
            if let Some(dir) = &dir {
                fs::write(dir.join(format!("long-{label}-{budget}.json")),json!({"history_chars":budget,"expected":expected,"events":run.envelopes,"requests":run.requests,"results":pages}).to_string()).unwrap();
            }
            assert_eq!(returned.len(), pages.len());
            assert_eq!(returned[0].2, &expected);
            let mut joined = String::new();
            for (index, (id, text)) in pages.iter().enumerate() {
                assert_eq!(id, returned[index].0);
                assert_eq!(
                    returned[index].1,
                    Some(if index == 0 { "git_diff" } else { "git_output" })
                );
                assert!(text.chars().count() <= budget && !text.contains("chars omitted"));
                let (header, body) = text.split_once('\n').unwrap();
                assert!(!body.is_empty());
                assert!(
                    header.starts_with(&format!(
                        "Git page {}:{}/{} ",
                        returned[0].0,
                        joined.len(),
                        expected.len()
                    )),
                    "{header}"
                );
                joined.push_str(body);
                assert_eq!(header.ends_with(" END"), index + 1 == pages.len());
            }
            assert_eq!(joined.len(), expected.len());
            assert_eq!(joined, expected);
            assert!(pages.len() > 2);
            println!(
                "{label} budget={budget} pages={} bytes={}",
                pages.len(),
                joined.len()
            );
        }
    }
}
