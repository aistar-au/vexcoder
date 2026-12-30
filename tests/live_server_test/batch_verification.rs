//! Exercise the process exit and the JSONL records together.
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tokio::process::Command;

const POLICY: &str = "[task]
intent='edit'
skill='rename'
instruction='Rename a to b in a.rs.'
[[task.bindings]]
file='a.rs'
identifier='a'
replacement='b'
scope={function='f'}";

const WRONG: &str = "fn f(){let b=1;use_it(b);}\n";
const EXACT: &str = "fn f(){let b=0;use_it(b);}\n";

fn reply(patch: Option<&str>) -> String {
    let (delta, finish) = if let Some(content) = patch {
        let args = json!({"path":"a.rs","content":content});
        let (tool, args) = if content == WRONG {
            #[cfg(windows)]
            let args = json!({"command":"cmd","args":["/C","copy","/Y","/B","wrong.rs","a.rs"]});
            #[cfg(not(windows))]
            let args = json!({"command":"cp","args":["wrong.rs","a.rs"]});
            ("run_command", args)
        } else {
            ("apply_patch", args)
        };
        let call = json!({"index":0,"id":"change","type":"function","function":{"name":tool,"arguments":args.to_string()}});
        (json!({"tool_calls":[call]}), "tool_calls")
    } else {
        (json!({"content":"DONE"}), "stop")
    };
    let start = json!({"choices":[{"index":0,"delta":delta,"finish_reason":null}]});
    let end = json!({"choices":[{"index":0,"delta":{},"finish_reason":finish}]});
    format!("data: {start}\n\ndata: {end}\n\ndata: [DONE]\n\n")
}

async fn check_failure(content: &'static str, exec: bool, expected: &str, count: usize) {
    run_case(
        content,
        exec,
        expected,
        count,
        POLICY,
        "fn f(){let a=0;use_it(a);}\n",
    )
    .await;
}

async fn run_case(
    content: &'static str,
    exec: bool,
    expected: &str,
    count: usize,
    policy: &str,
    source: &str,
) {
    let requests = Arc::new(AtomicUsize::new(0));
    let calls = requests.clone();
    let handler = move || {
        let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
        async move {
            (
                [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                reply(first.then_some(content)),
            )
        }
    };
    let router = Router::new().route("/v1/chat/completions", post(handler));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let space = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let root = space.path();
    std::fs::create_dir_all(root.join(".agents/skills")).unwrap();
    std::fs::write(root.join(".agents/skills/registry.toml"),
        "[[skills]]\nname='rename'\nversion='1'\nsource='workspace'\npath='rename'\nchecks=[{kind='absent_identifier'},{kind='rename_only'}]").unwrap();
    std::fs::write(root.join("a.rs"), source).unwrap();
    if content == WRONG {
        std::fs::write(root.join("wrong.rs"), content).unwrap();
    }
    std::fs::create_dir(root.join(".vex")).unwrap();
    std::fs::write(
        root.join(".vex/config.toml"),
        format!("model_url='http://{address}/v1/chat/completions'\nmodel_name='local/default'\n"),
    )
    .unwrap();
    #[cfg(windows)]
    let check =
        "program='cmd'\nargs=['/C','echo ran>>checks & echo error: wrong result & exit /B 7']";
    #[cfg(not(windows))]
    let check = "program='sh'\nargs=['-c','echo ran >> checks; echo error: wrong result; exit 7']";
    let check = if count == 0 {
        if cfg!(windows) {
            "program='cmd'\nargs=['/C','echo ran>>checks']"
        } else {
            "program='sh'\nargs=['-c','echo ran >> checks']"
        }
    } else {
        check
    };
    std::fs::write(
        root.join(".vex/validate.toml"),
        format!("[[commands]]\nlabel='fixture'\n{check}\n"),
    )
    .unwrap();
    let mut run = Command::new(env!("CARGO_BIN_EXE_vex"));
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if name.starts_with("VEX_") || name.contains("PROXY") {
            run.env_remove(key);
        }
    }
    run.current_dir(root)
        .args(["-f", "-p", policy, "-m", "jsonl"])
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("VEX_KEYRING_DISABLED", "1")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    if exec {
        run.arg("exec");
    }
    let output = tokio::time::timeout(Duration::from_secs(60), run.output())
        .await
        .unwrap()
        .unwrap();
    server.abort();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let records: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    // An approved command emits its own record before the response.
    let records = if content == WRONG && count > 0 {
        assert_eq!(records.len(), 3, "{records:?}");
        assert_eq!(records[0]["response"], "");
        &records[1..]
    } else {
        &records[..]
    };
    assert_eq!(records.len(), 2, "{records:?}");
    assert_eq!(records[1]["summary"], true);
    assert_eq!(
        records[1]["status"],
        if exec || count == 0 {
            "Failed"
        } else {
            "MaxTurnsReached"
        },
        "{records:?}"
    );
    assert!(
        records[0]["response"].as_str().unwrap().contains(expected),
        "{records:?}"
    );
    assert!(
        !records[0]["response"]
            .as_str()
            .unwrap()
            .contains("Validation passed")
    );
    assert_eq!(requests.load(Ordering::SeqCst), count);
    assert_eq!(
        std::fs::read_to_string(root.join("a.rs")).unwrap(),
        if count == 0 { source } else { content }
    );
    if content == EXACT {
        assert_eq!(
            std::fs::read_to_string(root.join("checks"))
                .unwrap()
                .lines()
                .count(),
            1
        );
    } else {
        assert!(!root.join("checks").exists());
    }
}

#[tokio::test]
async fn batch_process_rejects_wrong_bytes() {
    check_failure(
        WRONG,
        false,
        "Change outside the requested rename at a.rs:1.",
        2,
    )
    .await;
}

#[tokio::test]
async fn batch_process_fails_on_validation_error() {
    check_failure(
        EXACT,
        false,
        "Exit 7. 1 check failed. fixture. error: wrong result",
        1,
    )
    .await;
}

#[tokio::test]
async fn batch_exec_stops_on_the_third_identical_failure() {
    // The initial write is followed by three stops on the same revision.
    check_failure(
        WRONG,
        true,
        "Check failed 3 times. Change outside the requested rename at a.rs:1.",
        4,
    )
    .await;
}

const BEFORE: &str =
    "fn f(){\nlet a=0;use_it(a);let lost_count=\"lost\"; // lost\n}\nfn other(){let lost=1;}\n";
const AFTER: &str =
    "fn f(){\nlet b=0;use_it(b);let lost_count=\"lost\"; // lost\n}\nfn other(){let lost=1;}\n";

fn with_missing_name(policy: &str, scope: &str) -> String {
    let both = policy.replace("Rename a to b", "Rename a to b and lost to found");
    format!(
        "{both}\n[[task.bindings]]\nfile='a.rs'\nidentifier='lost'\nreplacement='found'\nscope={{ {scope} }}"
    )
}

const SCOPES: [(&str, &str); 2] = [
    ("function='f'", "function f"),
    ("first=2,last=2,before='fn f(){',after='}'", "lines 2-2"),
];

#[tokio::test]
async fn batch_refuses_missing_original_identifier_before_any_request() {
    for (scope, label) in SCOPES {
        let task = with_missing_name(POLICY, scope);
        let reason = format!("Missing identifier lost in a.rs ({label})");
        run_case(AFTER, false, &reason, 0, &task, BEFORE).await;
    }
}
