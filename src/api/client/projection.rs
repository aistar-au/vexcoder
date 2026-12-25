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
pub(crate) struct Projection {
    names: Vec<String>,
    /// Where each block ends in `bytes`.
    ends: Vec<usize>,
    bytes: Vec<u8>,
}

/// All that comes before the history.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PromptHead {
    pub(crate) model: String,
    pub(crate) protocol: &'static str,
    pub(crate) system: u128,
    pub(crate) tools: u128,
}

/// How a request begins compared with the one before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Common {
    pub(crate) bytes: usize,
    /// The first block of the earlier request that is not there any more or not the same.
    pub(crate) first_change: Option<String>,
}

impl Projection {
    pub(crate) fn of(dialect: &str, payload: &Value) -> Self {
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

    pub(crate) fn len(&self) -> usize {
        self.bytes.len()
    }

    pub(crate) fn digest(&self) -> String {
        format!("{:032x}", xxh3_128(&self.bytes))
    }

    pub(crate) fn common_with(&self, earlier: &Self) -> Common {
        let same = self.bytes.iter().zip(&earlier.bytes);
        let bytes = same.take_while(|(one, other)| one == other).count();
        let changed = earlier.ends.iter().position(|end| *end > bytes);
        Common {
            bytes,
            first_change: changed.map(|at| earlier.names[at].clone()),
        }
    }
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
