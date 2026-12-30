//! ADR-047 limits provider syntax to the ingress.
use std::fs;
use std::path::{Path, PathBuf};

const INGRESS: [&str; 3] = [
    "src/api/",
    "src/runtime/json_handoff/protocol_ingress.rs",
    "src/runtime/json_handoff/protocol_ingress/",
];
/// The protocol is a setting. These files read and store it.
const PROTOCOL_SETTING: [&str; 2] = ["src/config.rs", "src/config/"];
const PROVIDER_WORDS: [&str; 17] = [
    "<tool_call",
    "</tool_call",
    "<function=",
    "<parameter=",
    "<think",
    "</think",
    "toolu_tagged_",
    "reasoning_content",
    "finish_reason",
    "stop_reason",
    "\"tool_calls\"",
    "\"function_call\"",
    "\"tool_use\"",
    "StreamTextNormaliser",
    "ProviderContentBlock",
    "ChatCompatChunk",
    "ModelProtocol::",
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Lines outside the ingress that hold a provider word. Tests may hold them.
fn violations(path: &str, source: &str) -> Vec<String> {
    let is_test = path.contains("/tests/") || path.ends_with("tests.rs");
    if is_test || INGRESS.iter().any(|allowed| path.starts_with(allowed)) {
        return Vec::new();
    }
    let production = source.split("#[cfg(test)]\nmod ").next().unwrap_or(source);
    let setting = PROTOCOL_SETTING.iter().any(|file| path.starts_with(file));
    let mut found = Vec::new();
    for (index, line) in production.lines().enumerate() {
        // ValidationStop describes a local command. A provider field on the
        // same line still belongs to the protocol parser.
        let line = match path {
            "src/runtime/validation.rs" => line
                .replace("pub stop_reason: Option<ValidationStop>", "")
                .replace(
                    "stop_reason: (output.exit_code < 0).then_some(ValidationStop::MissingExit)",
                    "",
                )
                .replace("stop_reason: Some(reason)", "")
                .replace("output.stop_reason", ""),
            "src/app/commands/run.rs" => line.replace("output.stop_reason", ""),
            "src/runtime/edit_loop.rs" => line.replace("o.stop_reason.is_none()", ""),
            _ => line.to_owned(),
        };
        for word in PROVIDER_WORDS {
            if line.contains(word) && !(setting && word == "ModelProtocol::") {
                found.push(format!("{path}:{}: {word}", index + 1));
            }
        }
    }
    found
}

#[test]
fn plan_00_no_downstream_parser() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    assert!(files.len() > 200, "the scan must see the whole source tree");
    let mut found = Vec::new();
    for file in files {
        let path = file.strip_prefix(root).unwrap().to_string_lossy();
        let path = path.replace('\\', "/");
        found.extend(violations(&path, &fs::read_to_string(&file).unwrap()));
    }
    found.sort();
    assert!(
        found.is_empty(),
        "Only the ingress may read provider formats. Move this into src/api/stream:\n{}",
        found.join("\n")
    );
}

#[test]
fn plan_00_scan_finds_a_planted_parser() {
    assert_eq!(
        violations(
            "src/runtime/validation.rs",
            "output.stop_reason == event.stop_reason"
        )
        .len(),
        1
    );
    let parser = "fn f(t: &str) {\n    t.find(\"<tool_call>\");\n}\n";
    assert_eq!(
        violations("src/app/render.rs", parser),
        ["src/app/render.rs:2: <tool_call"]
    );
    assert!(violations("src/api/stream/text_normaliser.rs", parser).is_empty());
    let in_test = format!("fn g() {{}}\n#[cfg(test)]\nmod tests {{\n{parser}}}\n");
    assert!(violations("src/app/render.rs", &in_test).is_empty());
}

/// The model request has one HTTP sender, shared by streaming and JSON.
#[test]
fn plan_05_single_egress() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths = Vec::new();
    rust_files(&root.join("src/api"), &mut paths);
    let mut senders = Vec::new();
    for path in paths {
        let file = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if file.contains("/tests/") || file.ends_with("tests.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for _ in source.match_indices(".post(") {
            senders.push(file.clone());
        }
    }
    senders.sort();
    assert_eq!(
        senders,
        ["src/api/stream_ingress.rs"],
        "Route model requests through the shared sender"
    );
}

#[test]
fn plan_05_round_facts_own_recovery() {
    let worker = include_str!("../src/state/conversation/send_message.rs");
    assert!(
        !worker.contains("CallRecovery::"),
        "The ingress decides which correction belongs to the round"
    );
}
