//! What of a request the model gets to see, as blocks in the order of the wire. Nothing is sorted
//! and nothing is left out in silence, so two requests can be compared from the start. Text and
//! arguments stay in memory. Only lengths and digests go into a record.
use serde_json::Value;
use xxhash_rust::xxh3::xxh3_128;

/// They steer how the answer is made. No template renders them.
const NOT_RENDERED: [&str; 11] = [
    "max_tokens",
    "temperature",
    "top_p",
    "stream",
    "stream_options",
    "stop",
    "stop_sequences",
    "return_progress",
    "timings_per_token",
    "cache_prompt",
    "id_slot",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::api::client) struct Projection {
    names: Vec<String>,
    /// Where each block ends in `bytes`.
    ends: Vec<usize>,
    bytes: Vec<u8>,
}

/// How a request begins compared with the one before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::api::client) struct Common {
    pub(in crate::api::client) bytes: usize,
    /// The first block of the earlier request that is not there any more or not the same.
    pub(in crate::api::client) first_change: Option<String>,
}

impl Projection {
    pub(in crate::api::client) fn of(dialect: &str, payload: &Value) -> Self {
        let mut out = Self::default();
        out.push("dialect", dialect);
        for name in ["model", "system"] {
            if let Some(value) = payload.get(name) {
                out.push(name, &value.to_string());
            }
        }
        let list = |name: &str| payload[name].as_array().into_iter().flatten().enumerate();
        for (at, tool) in list("tools") {
            out.push(&format!("tools[{at}]"), &tool.to_string());
        }
        for (name, value) in payload.as_object().into_iter().flatten() {
            let apart = ["model", "system", "tools", "messages"].contains(&name.as_str());
            if !apart && !NOT_RENDERED.contains(&name.as_str()) {
                out.push(name, &value.to_string());
            }
        }
        for (at, message) in list("messages") {
            out.push(&format!("messages[{at}]"), &message.to_string());
        }
        out
    }

    /// The length comes first, so no text can look like the start of another block.
    fn push(&mut self, name: &str, text: &str) {
        let head = format!("{name}:{}:", text.len());
        self.bytes.extend_from_slice(head.as_bytes());
        self.bytes.extend_from_slice(text.as_bytes());
        self.names.push(name.into());
        self.ends.push(self.bytes.len());
    }

    pub(in crate::api::client) fn len(&self) -> usize {
        self.bytes.len()
    }

    pub(in crate::api::client) fn digest(&self) -> String {
        format!("{:032x}", xxh3_128(&self.bytes))
    }

    pub(in crate::api::client) fn common_with(&self, earlier: &Self) -> Common {
        let same = self.bytes.iter().zip(&earlier.bytes);
        let bytes = same.take_while(|(one, other)| one == other).count();
        let changed = earlier.ends.iter().position(|end| *end > bytes);
        Common {
            bytes,
            first_change: changed.map(|at| earlier.names[at].clone()),
        }
    }
}

pub(in crate::api::client) fn receipt(protocol: &str, payload: &Value) -> Value {
    let projected = Projection::of(protocol, payload);
    let mut ids = Vec::new();
    for message in payload["messages"].as_array().into_iter().flatten() {
        if let Some(id) = message.get("tool_call_id") {
            ids.push(id);
        }
        for block in message["content"].as_array().into_iter().flatten() {
            if let Some(id) = block.get("tool_use_id") {
                ids.push(id);
            }
        }
    }
    serde_json::json!({"projected_prompt_bytes":projected.len(),"projected_prompt_xxh3":projected.digest(),"delivered_call_ids":ids})
}

pub(super) fn check_profile(
    client: &super::ApiClient,
    wire: &Value,
    path: &str,
    window: usize,
    targeted: bool,
) {
    let b = client.budget();
    assert_eq!((b.window, b.known), (window, true));
    let names: Vec<_> = wire["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            t["name"]
                .as_str()
                .or_else(|| t["function"]["name"].as_str())
                .unwrap()
        })
        .collect();
    if targeted {
        assert_eq!(
            names,
            ["read_file", "apply_patch", "edit_file", "search_files"]
        );
    } else {
        assert!(names.contains(&"write_file"));
    }
    assert_eq!(wire["max_tokens"], b.output);
    let result = (b.prompt / 8).clamp(256, 2048);
    let encoded = crate::runtime::token_count::token_count(&wire.to_string());
    let shortfall = (encoded + 2 * result).saturating_sub(b.prompt);
    eprintln!(
        "{path} targeted={targeted} window={window} tools={} encoded={encoded} output={} margin={} result={result} shortfall={shortfall}",
        names.len(),
        b.output,
        window / 16
    );
    if targeted || window == 8192 {
        assert_eq!(shortfall, 0);
        let system = wire["system"]
            .as_str()
            .or_else(|| wire["messages"][0]["content"].as_str())
            .unwrap();
        if targeted {
            let schemas: std::collections::HashMap<_, _> =
                crate::api::client::builtin_tool_schemas().collect();
            for (name, tool) in names.iter().zip(wire["tools"].as_array().unwrap()) {
                let sent = tool
                    .get("input_schema")
                    .unwrap_or(&tool["function"]["parameters"]);
                assert_eq!(sent, &schemas[*name], "{path} {name}");
                if *name == "edit_file" {
                    assert_eq!(sent["additionalProperties"], false);
                    assert_eq!(sent["properties"]["old_str"]["minLength"], 1);
                    assert!(sent["properties"]["new_str"].get("minLength").is_none());
                }
            }
            let base = system.split_once("\n\n---").unwrap().0;
            assert!(!base.contains("then edit_file"));
            assert!(!base.contains("Do not repeat an identical call"));
            assert!(base.contains("requested tool"));
            assert!(base.contains("Read back"));
            assert!(crate::runtime::token_count::token_count(base) <= 183);
        }
        assert!(system.contains("rule one\n[project instructions: end]"));
        assert!(system.contains("note one\n</memory>"));
    }
}

#[test]
fn read_profile_shares_only_apply_to_local_read_profiles() {
    use super::{ApiClient, ModelProtocol, local_stream_test_config};
    use crate::test_support::{ENV_LOCK, EnvRestore, test_set_var};
    let guard = ENV_LOCK.blocking_lock();
    let project = "VEX_MAX_PROJECT_INSTRUCTIONS_TOKENS";
    let memory = "VEX_MAX_MEMORY_TOKENS";
    let _project = EnvRestore::capture(&guard, project);
    let _memory = EnvRestore::capture(&guard, memory);
    guard.remove_var(project);
    guard.remove_var(memory);
    let local = "http://localhost/v1/messages";
    let line = "word ".repeat(180);
    let build = |url: &str, targeted, window| {
        let mut config = local_stream_test_config(url.into(), ModelProtocol::MessagesV1);
        config.api_client.read_profile.targeted = targeted;
        config.api_client.read_profile.context_tokens = window;
        ApiClient::new(&config)
            .unwrap()
            .with_notes_content(Some(line.clone()))
            .with_project_instructions(Some(line.repeat(2)))
            .system_prompt()
    };
    assert!(!build(local, true, Some(4096)).contains(line.trim()));
    for prompt in [
        build(local, false, None),
        build("https://remote.invalid/v1/messages", true, Some(4096)),
    ] {
        assert!(prompt.contains(line.repeat(2).trim()) && prompt.contains("<memory>"));
    }
    test_set_var(&guard, project, "400");
    let prompt = build(local, true, Some(4096));
    assert!(prompt.contains(line.repeat(2).trim()) && !prompt.contains("<memory>"));
    test_set_var(&guard, memory, "200");
    assert!(build(local, true, Some(4096)).contains("<memory>"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request() -> Value {
        json!({ "model": "m", "system": "rules", "max_tokens": 5, "tool_choice": "auto",
            "tools": [{ "name": "a", "description": "one" }, { "name": "b", "description": "two" }],
            "messages": [{ "role": "user", "content": "[1]" }] })
    }

    fn change(from: &Value, to: &Value) -> Option<String> {
        let (from, to) = (Projection::of("chat", from), Projection::of("chat", to));
        assert_eq!(from == to, from.digest() == to.digest());
        to.common_with(&from).first_change
    }

    #[test]
    fn a_request_that_only_grows_changes_nothing_before() {
        let first = request();
        let mut next = first.clone();
        next["max_tokens"] = json!(9);
        assert_eq!(change(&first, &next), None);
        let more = json!({ "role": "assistant", "content": "x" });
        next["messages"].as_array_mut().unwrap().push(more);
        assert_eq!(change(&first, &next), None);
        let (small, large) = (
            Projection::of("chat", &first),
            Projection::of("chat", &next),
        );
        assert_eq!(large.common_with(&small).bytes, small.len());
        assert_eq!(
            small.common_with(&large).first_change.unwrap(),
            "messages[1]"
        );
    }

    #[test]
    fn every_change_of_the_wire_names_its_first_block() {
        let first = request();
        let changed = |act: &dyn Fn(&mut Value)| {
            let mut next = first.clone();
            act(&mut next);
            change(&first, &next)
        };
        let order = changed(&|r| r["tools"].as_array_mut().unwrap().reverse());
        assert_eq!(order.unwrap(), "tools[0]");
        let words = changed(&|r| r["tools"][1]["description"] = json!("2"));
        assert_eq!(words.unwrap(), "tools[1]");
        assert_eq!(
            changed(&|r| r["system"] = json!("notes")).unwrap(),
            "system"
        );
        assert_eq!(changed(&|r| r["model"] = json!("n")).unwrap(), "model");
        assert_eq!(
            changed(&|r| r["tool_choice"] = json!("any")).unwrap(),
            "tool_choice"
        );
        assert_eq!(
            changed(&|r| r["messages"][0]["content"] = json!("[2]")).unwrap(),
            "messages[0]"
        );
        let (chat, other) = (
            Projection::of("chat", &first),
            Projection::of("messages", &first),
        );
        assert_eq!(other.common_with(&chat).first_change.unwrap(), "dialect");
    }
}
