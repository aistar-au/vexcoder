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

// Each entry counts a constructor or request site. Discovery uses GET.
// Provider positions are local to a round. Only the writer assigns task positions.
type Sites = &'static [(&'static str, usize)];
const SITES: &[(&str, Sites)] = &[
    (
        ".post(",
        &[
            ("src/api/stream_ingress.rs", 1),
            ("src/tools/embed.rs", 2),
            ("src/state/conversation/tools/mod.rs", 1),
        ],
    ),
    ("Method::POST", &[]),
    (
        "StreamParser::",
        &[
            ("src/api/stream_ingress.rs", 1),
            ("src/api/stream_ingress/non_stream.rs", 1),
        ],
    ),
    (
        "RuntimeEnvelopeNormalizer::",
        &[("src/runtime/task_run.rs", 1)],
    ),
    (
        "ProviderRound::",
        &[("src/api/stream/ingress_adapter.rs", 1)],
    ),
    (
        "Event::default(",
        &[
            ("src/server/sse.rs", 1),
            ("src/server/handlers/session.rs", 1),
        ],
    ),
    (
        "Sse::new(",
        &[
            ("src/server/sse.rs", 1),
            ("src/server/handlers/session.rs", 1),
        ],
    ),
    (
        ".get(url)",
        &[
            ("src/api/client/protocol_discovery.rs", 1),
            ("src/doctor.rs", 1),
        ],
    ),
    (".get(&props_url)", &[("src/api/client/mod.rs", 1)]),
    (".get(&models_url)", &[("src/api/client/mod.rs", 1)]),
];

fn production(source: &str) -> String {
    let mut body = String::new();
    let mut lines = source.lines();
    while let Some(line) = lines.next() {
        if line == "#[cfg(test)]" {
            // Skip just this item so a later function stays in the scan.
            for row in lines.by_ref() {
                if row.starts_with('#') {
                    continue;
                }
                if row.ends_with(';') || row.ends_with('}') {
                    break;
                }
                if row.ends_with('{') {
                    for inner in lines.by_ref() {
                        if inner == "}" {
                            break;
                        }
                    }
                    break;
                }
            }
        } else if !line.trim_start().starts_with("//") {
            body.push_str(line);
            body.push('\n');
        }
    }
    body
}

fn ownership(path: &str, body: &str) -> Vec<String> {
    let mut compact = body.split_whitespace().collect::<String>();
    // The session task index also has a method named post.
    if path == "src/app/subtask_orchestrator/mod.rs" {
        compact = compact.replace("merge.post(", "");
    }
    let mut errors = Vec::new();
    for &(site, owners) in SITES {
        let expected = owners
            .iter()
            .find(|(file, _)| *file == path)
            .map_or(0, |o| o.1);
        let count = compact.matches(site).count();
        if count != expected {
            errors.push(format!(
                "{path} uses {site} {count} times, expected {expected}"
            ));
        }
    }
    errors
}

/// Lines outside the ingress that hold a provider word. Tests may hold them.
fn violations(path: &str, source: &str) -> Vec<String> {
    let is_test = path.contains("/tests/") || path.ends_with("tests.rs");
    if is_test || path == "src/api/mock_client.rs" {
        return Vec::new();
    }
    let production = production(source);
    let mut found = ownership(path, &production);
    if INGRESS.iter().any(|allowed| path.starts_with(allowed)) {
        return found;
    }
    let setting = PROTOCOL_SETTING.iter().any(|file| path.starts_with(file));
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
    for &(_, owners) in SITES {
        for &(owner, _) in owners {
            assert!(root.join(owner).is_file(), "missing {owner}");
        }
    }
    let mut paths = Vec::new();
    rust_files(&root.join("src"), &mut paths);
    let mut failures = Vec::new();
    for path in paths {
        let file = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if file.contains("/tests/")
            || file.ends_with("tests.rs")
            || file == "src/api/mock_client.rs"
        {
            continue;
        }
        failures.extend(ownership(
            &file,
            &production(&fs::read_to_string(path).unwrap()),
        ));
    }
    failures.sort();
    assert!(
        failures.is_empty(),
        "Route model requests through the shared sender and preserve each boundary. {failures:?}"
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

#[test]
fn plan_05_injected_bypasses_fail_at_each_boundary() {
    for snippet in [
        "agent . post (url)",
        "agent.request(reqwest::Method::POST, url)",
        "StreamParser::for_provider()",
        "RuntimeEnvelopeNormalizer::new(task)",
        "Event::default().data(bytes)",
        "Sse::new(stream)",
    ] {
        let with_tests = format!("#[cfg(test)]\nmod tests {{}}\nfn extra() {{ {snippet}; }}");
        assert!(
            !violations("src/batch_mode.rs", &with_tests).is_empty(),
            "{snippet}"
        );
    }
}
