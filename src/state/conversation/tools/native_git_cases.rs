// Installed only in a disposable checkout as a child of conversation::tools.
use super::{check_arguments, routing::call_tool_routing};
use crate::tools::ToolOperator;
use serde_json::{Value, json};
use std::{fs, process::Command};

struct Repo(tempfile::TempDir);
impl Repo {
    fn git(&self, args: &[&str]) -> String {
        let o = Command::new("git")
            .current_dir(self.0.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout)
            .unwrap()
            .trim_end_matches('\n')
            .into()
    }
    fn write(&self, file: &str, text: &str) {
        fs::write(self.0.path().join(file), text).unwrap();
    }
    fn new() -> Self {
        let r = Self(tempfile::tempdir().unwrap());
        r.git(&["init", "-q"]);
        for (k, v) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("core.autocrlf", "false"),
            ("commit.gpgSign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            r.git(&["config", k, v]);
        }
        r.write("a.txt", "old\n");
        r.git(&["add", "--", "a.txt"]);
        r.git(&["commit", "-qm", "base"]);
        r
    }
    fn call(&self, n: &str, mut a: Value) -> Result<String, String> {
        check_arguments(n, &mut a, false, &[])?;
        call_tool_routing(&ToolOperator::new(self.0.path().into()), n, &a)
            .map_err(|e| e.to_string())
    }
}
#[test]
fn arguments_and_aliases() {
    for (n, a) in [
        ("git_status", json!({"short":"true"})),
        ("git_diff", json!({"cached":1})),
        ("git_log", json!({"max_count":0})),
        ("git_log", json!({"max_count":101})),
        ("git_log", json!({"max_count":1.5})),
        ("git_show", json!({})),
        ("git_show", json!({"revision":"  --help"})),
        ("git_show", json!({"revision":"HEAD\0bad"})),
        ("git_add", json!({"path":"a\0b"})),
        ("git_status", json!({"path":"a\0b"})),
        ("git_diff", json!({"path":"a\0b"})),
        ("git_commit", json!({"message":"a\0b"})),
        ("git_output", json!({"cursor":"tx_1122:3"})),
        ("git_add", json!({"path":"a","file":"b"})),
        ("git_commit", json!({"message":false})),
        ("git_status", json!({"unknown":true})),
    ] {
        assert!(
            check_arguments(n, &mut a.clone(), false, &[]).is_err(),
            "{n} {a}"
        );
    }
    for (n, mut a, expected, tag) in [
        (
            "git_log",
            json!({"max_count":"2"}),
            json!({"max_count":2}),
            true,
        ),
        (
            "git_diff",
            json!({"cached":"true"}),
            json!({"cached":true}),
            true,
        ),
        ("git_status", json!({"path":null}), json!({}), false),
        (
            "git_add",
            json!({"file_path":"a"}),
            json!({"path":"a"}),
            false,
        ),
        (
            "git_commit",
            json!({"msg":"test"}),
            json!({"message":"test"}),
            false,
        ),
    ] {
        check_arguments(n, &mut a, tag, &[]).unwrap();
        assert_eq!(a, expected);
    }
}
#[test]
fn status_preserves_xy() {
    let r = Repo::new();
    r.write("a.txt", "new\n");
    assert_eq!(
        r.call("git_status", json!({})).unwrap(),
        r.git(&["status", "--short"]),
        "Git status uses XY columns"
    );
}
#[test]
fn diff_and_index_are_distinct() {
    let r = Repo::new();
    assert_eq!(r.call("git_status", json!({})).unwrap(), "No changes.");
    assert_eq!(
        r.call("git_diff", json!({"cached":true})).unwrap(),
        "Nothing is staged."
    );
    r.write("a.txt", "staged\n");
    r.call("git_add", json!({"path":"a.txt"})).unwrap();
    r.write("a.txt", "later\n");
    for cached in [true, false] {
        let mut args = vec!["diff"];
        if cached {
            args.push("--cached");
        }
        args.extend(["--", "a.txt"]);
        assert_eq!(
            r.call("git_diff", json!({"cached":cached,"path":"a.txt"}))
                .unwrap(),
            r.git(&args)
        );
    }
    assert_eq!(
        r.call("git_status", json!({"short":false})).unwrap(),
        r.git(&["status"])
    );
}
#[test]
fn log_accepts_integral_json_number() {
    let r = Repo::new();
    r.git(&["commit", "--allow-empty", "-qm", "next"]);
    assert_eq!(
        r.call("git_log", json!({"max_count":1.0})).unwrap(),
        r.git(&["log", "--oneline", "-n1"])
    );
}
#[test]
fn log_show_and_refusals() {
    let r = Repo::new();
    for i in 1..=11 {
        r.git(&["commit", "--allow-empty", "-qm", &i.to_string()]);
    }
    for n in [1, 10, 100] {
        let a = if n == 10 {
            json!({})
        } else {
            json!({"max_count":n})
        };
        assert_eq!(
            r.call("git_log", a).unwrap(),
            r.git(&["log", "--oneline", &format!("-n{n}")])
        );
    }
    // One bare line was taken for a result that lacks its files, and a sentence for the answer.
    let bare = r.git(&["show", "--stat", "--oneline", "HEAD", "--"]);
    let told = r.call("git_show", json!({"revision":"HEAD"})).unwrap();
    assert_eq!(told, bare + "\n 0 files changed");
    let file = r.git(&["rev-parse", "HEAD:a.txt"]);
    for rev in ["HEAD~11", file.as_str()] {
        assert_eq!(
            r.call("git_show", json!({"revision":rev})).unwrap(),
            r.git(&["show", "--stat", "--oneline", rev, "--"])
        );
    }
    for rev in ["", "--help", "unknown-revision"] {
        assert!(r.call("git_show", json!({"revision":rev})).is_err());
    }
}
#[test]
fn add_stages_only_named_file() {
    let r = Repo::new();
    r.write("a[1].txt", "intended");
    r.write("a1.txt", "other");
    r.call("git_add", json!({"path":"a[1].txt"})).unwrap();
    assert_eq!(r.git(&["diff", "--cached", "--name-only"]), "a[1].txt");
}
#[test]
fn add_preserves_path_spaces() {
    let r = Repo::new();
    r.write(" a.txt", "intended");
    r.write("a.txt", "other");
    r.call("git_add", json!({"path":" a.txt"})).unwrap();
    assert_eq!(r.git(&["diff", "--cached", "--name-only"]), " a.txt");
}
#[test]
fn add_and_commit_exact_tree() {
    let r = Repo::new();
    let base = r.git(&["rev-parse", "HEAD"]);
    r.write("-two words.txt", "one\n");
    r.write("a.txt", "later\n");
    r.call("git_add", json!({"path":"-two words.txt"})).unwrap();
    assert_eq!(
        r.git(&["diff", "--cached", "--name-only"]),
        "-two words.txt"
    );
    let tree = r.git(&["write-tree"]);
    r.call("git_commit", json!({"message":"only one"})).unwrap();
    assert_eq!(r.git(&["rev-parse", "HEAD^{tree}"]), tree);
    assert_eq!(r.git(&["rev-parse", "HEAD^"]), base);
    assert_eq!(r.git(&["log", "-1", "--format=%B"]), "only one");
    assert_eq!(r.git(&["diff", "--name-only"]), "a.txt");
}
#[test]
fn failure_leaves_head_and_index_alone() {
    let r = Repo::new();
    let before = (r.git(&["rev-parse", "HEAD"]), r.git(&["write-tree"]));
    for (n, a) in [
        ("git_add", json!({"path":"missing"})),
        ("git_add", json!({"path":"../outside"})),
        ("git_commit", json!({"message":"   "})),
        ("git_commit", json!({"message":"empty"})),
    ] {
        assert!(r.call(n, a).is_err());
        assert_eq!(
            (r.git(&["rev-parse", "HEAD"]), r.git(&["write-tree"])),
            before
        );
    }
}

// The Python cell handles bytes only. Vexcoder parses each saved SSE stream.
fn observed(bytes: &[u8], width: usize) -> (Value, Value) {
    use crate::api::stream::StreamParser;
    let mut parser = StreamParser::new();
    let mut events = Vec::new();
    for part in bytes.chunks(width) {
        events.extend(parser.process(part).unwrap());
    }
    events.extend(parser.finish());
    let trace = json!(events);
    let frames = trace.as_array().unwrap();
    let mut calls = Vec::new();
    let mut ids = std::collections::BTreeMap::new();
    let mut closed = std::collections::BTreeSet::new();
    let mut reasons = Vec::new();
    let mut errors = Vec::new();
    let mut ends = 0;
    for (i, e) in frames.iter().enumerate() {
        assert_eq!(e["seq"], json!(i + 1));
        let s = &e["signal"];
        match s["type"].as_str().unwrap() {
            "tool_call_started" => {
                let id = s["tool_call_id"].as_str().unwrap();
                assert!(ids.insert(id, (calls.len(), &e["frame_id"])).is_none());
                calls.push(json!({"name":s["tool_name"],"args":s["arguments"]}));
            }
            "tool_call_arguments_delta" => {
                let id = s["tool_call_id"].as_str().unwrap();
                let (index, parent) = ids[id];
                assert_eq!(parent, &e["parent_frame_id"]);
                assert!(!closed.contains(id));
                if s["invalid_json"] == true {
                    errors.push(json!("invalid_json"));
                    closed.insert(id);
                }
                if s["arguments"].is_object() {
                    calls[index]["args"] = s["arguments"].clone();
                    closed.insert(id);
                }
            }
            "server_metadata" => {
                for k in ["finish_reason", "stop_reason"] {
                    if let Some(r) = s["metadata"][k].as_str() {
                        reasons.push(r);
                    }
                }
            }
            "error" => errors.push(s["code"].clone()),
            "pulse_end" => ends += 1,
            _ => {}
        }
    }
    (
        json!({"calls":calls,"errors":errors,"reasons":reasons,"ends":ends}),
        trace,
    )
}
#[test]
fn replay_native_git_stream() {
    let Some(dir) = std::env::var_os("NATIVE_CASE") else {
        return;
    };
    let d = std::path::PathBuf::from(dir);
    let b = fs::read(d.join("response.sse")).unwrap();
    let expected: Value =
        serde_json::from_slice(&fs::read(d.join("expected.json")).unwrap()).unwrap();
    let (out, trace) = observed(&b, usize::MAX);
    fs::write(d.join("events.json"), trace.to_string()).unwrap();
    fs::write(d.join("observed.json"), out.to_string()).unwrap();
    for width in [1, 17, 509] {
        assert_eq!(observed(&b, width).0, out, "different framing at {width}");
    }
    assert_eq!(out["ends"], 1);
    assert_eq!(out["errors"], json!([]));
    assert!(
        out["reasons"] == json!(["tool_calls"]) || out["reasons"] == json!(["tool_use"]),
        "{out}"
    );
    assert_eq!(out["calls"].as_array().unwrap().len(), 1);
    let call = &out["calls"][0];
    assert_eq!(call["name"], expected["name"]);
    let name = call["name"].as_str().unwrap();
    if let Some(schema) = expected.get("wire_schema") {
        let validator = jsonschema::validator_for(schema).unwrap();
        validator
            .validate(&call["args"])
            .expect("raw tool arguments violate the advertised schema");
    }
    let mut args = call["args"].clone();
    check_arguments(name, &mut args, false, &[]).unwrap();
    assert_eq!(args, expected["args"], "normalized inputs");
    assert_eq!(call["args"], args, "model required alias or null repair");
}
#[test]
fn git_diff_beyond_native_ceiling_is_an_explicit_error() {
    let r = Repo::new();
    let before = r.git(&["write-tree"]);
    r.write("a.txt", &"x".repeat(8 * 1024 * 1024 + 64));
    let error = r.call("git_diff", json!({"path":"a.txt"})).unwrap_err();
    assert!(error.contains("Git output exceeds limit"), "{error}");
    assert_eq!(before, r.git(&["write-tree"]));
}
