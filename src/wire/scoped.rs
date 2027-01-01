//! The v2 projection keeps v1 tags and positions. Repository access adds a
//! scope, which is required on the question and both decisions. A question
//! about a Git change adds the reviewed paths, tree and message.
use serde_json::{Value, json};
use std::sync::LazyLock;

fn scope() -> Value {
    let name = json!({"type":"string","minLength":1,"maxLength":100,"pattern":"^[A-Za-z0-9_.-]+$","not":{"enum":[".",".."]}});
    json!({
        "type":"object","additionalProperties":false,
        "required":["task","host","account","repository","operation"],
        "properties":{
            "task":name,"host":{"const":"github.com"},
            "account":{"type":"string","minLength":1,"maxLength":39,"pattern":"^[A-Za-z0-9-]+$"},
            "repository":{"type":"string","pattern":"^[A-Za-z0-9_.-]{1,100}/[A-Za-z0-9_.-]{1,100}$","not":{"pattern":"(^|/)[.]{1,2}(/|$)"}},
            "operation":{"oneOf":[{"const":"repository_read"}, {
                "type":"object","additionalProperties":false,"required":["mcp_handshake"],
                "properties":{"mcp_handshake":{
                    "type":"object","additionalProperties":false,"required":["server_id","transport"],
                    "properties":{"server_id":name,"transport":{"const":"stdio"}}
                }}
            }]}
        }
    })
}

fn review() -> Value {
    json!({
        "type":"object","additionalProperties":false,"required":["paths","path_count"],
        "properties":{
            "paths":{"type":"array","items":{"type":"string"}},
            "path_count":{"type":"integer","minimum":0},
            "tree":{"type":"string"},"message":{"type":"string"}
        }
    })
}

fn extend(variants: &mut Value) {
    for entry in variants.as_array_mut().expect("v1 variants") {
        let kind = entry["properties"]["type"]["const"]
            .as_str()
            .expect("v1 tag");
        if !matches!(
            kind,
            "approve_capability" | "deny_capability" | "approval_request" | "approval_resolved"
        ) {
            continue;
        }
        let question = kind == "approval_request";
        let mut required =
            json!({"required":["repository_scope"],"properties":{"scope":{"const":"once"}}});
        if question {
            required["required"] = json!(["repository_scope", "tool_name"]);
            required["properties"]["tool_name"] = json!({"const":"repository_preflight"});
        }
        entry["properties"]["repository_scope"] = json!({"$ref":"#/$defs/RepositoryScope"});
        entry["if"] = json!({"properties":{"capability":{"const":"network"}}});
        entry["then"] = required;
        entry["else"] = json!({"not":{"required":["repository_scope"]}});
        if question {
            entry["else"]["properties"] =
                json!({"tool_name":{"not":{"const":"repository_preflight"}}});
            entry["properties"]["review"] = json!({"$ref":"#/$defs/GitReview"});
            entry["allOf"] = json!([{
                "if":{"properties":{"capability":{"enum":["git-add","git-commit"]}}},
                "else":{"not":{"required":["review"]}}
            }]);
        }
    }
}
pub(crate) static REQUEST: LazyLock<Value> = LazyLock::new(|| {
    let mut req: Value =
        serde_json::from_str(include_str!("../../schemas/runtime_request_v1.json"))
            .expect("v1 request");
    req["$id"] = json!("https://vexcoder.com/schemas/runtime_request_v2.json");
    req["$defs"]["RepositoryScope"] = scope();
    extend(&mut req["oneOf"]);
    req
});
pub(crate) static ENVELOPE: LazyLock<Value> = LazyLock::new(|| {
    let mut env: Value =
        serde_json::from_str(include_str!("../../schemas/runtime_envelope_v1.json"))
            .expect("v1 envelope");
    env["$id"] = json!("https://vexcoder.com/schemas/runtime_envelope_v2.json");
    env["properties"]["version"]["const"] = json!(2);
    env["$defs"]["RepositoryScope"] = scope();
    env["$defs"]["GitReview"] = review();
    extend(&mut env["$defs"]["RuntimeSignal"]["oneOf"]);
    env
});

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Version {
    #[default]
    V1,
    V2,
}

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Repository {
    pub task: String,
    host: String,
    account: String,
    repository: String,
    operation: Operation,
}
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    RepositoryRead,
    McpHandshake {
        server_id: String,
        transport: String,
    },
}
pub(crate) static VALID_REQUEST: LazyLock<jsonschema::Validator> =
    LazyLock::new(|| jsonschema::validator_for(&REQUEST).expect("v2 request"));
pub(crate) static VALID_ENVELOPE: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
    jsonschema::draft202012::options()
        .should_validate_formats(true)
        .build(&ENVELOPE)
        .expect("v2 envelope")
});
impl Repository {
    pub(crate) fn preview(text: &str) -> Option<Self> {
        static CHECK: LazyLock<jsonschema::Validator> =
            LazyLock::new(|| jsonschema::validator_for(&scope()).expect("repository scope"));
        let repo: Self = serde_json::from_str(text).ok()?;
        CHECK
            .is_valid(&serde_json::to_value(&repo).ok()?)
            .then_some(repo)
    }
}
