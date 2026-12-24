//! Every task as a good model does it. That proves the recorder and the judge, not a model.

use super::live::{causes, scenes};
use super::live_run::record;
use super::provider::{End, Protocol, Provider, Step};
use super::surfaces::LIMIT;
use serde_json::{Value, json};
use std::path::Path;

fn one(name: &'static str, input: Value) -> Step {
    Step::Answer(vec![("p", name, input.to_string())], End::Calls)
}

fn read(path: &str) -> Step {
    one("read_file", json!({"path": path}))
}

fn edit(path: &str, old: &str, new: &str) -> Step {
    let input = json!({"path": path, "old_str": old, "new_str": new});
    one("edit_file", input)
}

fn python(args: &[&str]) -> Step {
    one("run_command", json!({"command": "python3", "args": args}))
}

fn search(query: &str) -> Step {
    one("search_files", json!({"query": query}))
}

fn good(scene: &str) -> Vec<Step> {
    let settings = || read("settings.toml");
    let five = || edit("settings.toml", "retry_limit = 3", "retry_limit = 5");
    let last = Step::Text("retry_limit is now 5 and timeout_seconds is 45.");
    match scene {
        "edit" => vec![settings(), five(), settings(), last],
        // The recorder damages the first edit.
        "broken" => vec![settings(), five(), five(), settings(), last],
        "cut" => {
            let rows = &scenes()["cut"].rows_after["data/states.jsonl"];
            let content: String = rows.iter().map(|row| format!("{row}\n")).collect();
            let whole = json!({"path": "data/states.jsonl", "content": content}).to_string();
            let half = whole[..whole.len() / 2].to_string();
            let call = |text, end| Step::Answer(vec![("p", "write_file", text)], end);
            vec![call(half, End::Limit), call(whole, End::Calls)]
        }
        "same" => {
            let marks = ["red", "green", "blue", "white"].map(|mark| python(&["mark.py", mark]));
            let mut steps = marks.to_vec();
            steps.push(read("marks.txt"));
            steps.push(Step::Text("The lines are red, green, blue and white."));
            steps
        }
        "fix" | "correct" => vec![
            python(&["test_shop.py"]),
            read("test_shop.py"),
            read("shop/prices.py"),
            read("shop/stock.py"),
            edit("shop/prices.py", "percent / 10)", "percent / 100)"),
            edit("shop/stock.py", "> count:", ">= count:"),
            python(&["test_shop.py"]),
            Step::Text("12 tests ran and all of them passed."),
        ],
        "reread" => {
            let day = |name: &str| read(&format!("logs/{name}.log"));
            // The script counts four bytes as a token, and the real model needs more for numbers.
            // So the three logs do not fill the window here, and these parts do.
            let part = |n: usize| {
                let input = json!({"path": "logs/tue.log", "offset": n, "limit": 30 - n});
                one("read_file", input)
            };
            let mut steps = vec![day("mon"), day("tue"), day("wed")];
            steps.extend((2..10).map(part));
            steps.push(day("mon"));
            steps.push(Step::Text("pump-4 in mon.log and pump-2 in wed.log."));
            steps
        }
        "survey" => vec![
            search("VEX_MAX_TOOL_ROUNDS"),
            one(
                "read_file",
                json!({"path": "src/state/conversation/history.rs", "offset": 256, "limit": 30}),
            ),
            search("resolve_max_tool_rounds"),
            Step::Text(
                "VEX_MAX_TOOL_ROUNDS, 12 for a local model and 24 otherwise. \
                 src/state/conversation/history.rs reads it in resolve_max_tool_rounds, \
                 send_message.rs calls it.",
            ),
        ],
        _ => panic!("{scene} has no script"),
    }
}

async fn play(name: &str, protocol: Protocol, steps: Vec<Step>) -> Vec<String> {
    let provider = Provider::start(protocol, 8_192, steps).await;
    let server = provider.url.strip_suffix(protocol.path()).unwrap();
    let program = Path::new(env!("CARGO_BIN_EXE_vex"));
    let scene = &scenes()[name];
    causes(&record(name, scene, protocol, server, program, LIMIT).await)
}

/// A good run of the scene is accepted. A run without one step is not, for the given cause.
async fn accepted_only_when_whole(name: &str, without: usize, cause: &str) {
    for protocol in Protocol::BOTH {
        let none: [String; 0] = [];
        let found = play(name, protocol, good(name)).await;
        assert_eq!(found, none, "{name} {protocol:?}");
        let mut steps = good(name);
        steps.remove(without);
        let causes = play(name, protocol, steps).await;
        assert_eq!(causes, [cause], "{name} {protocol:?} without a step");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_and_its_two_repairs() {
    for (name, without) in [("edit", 1), ("broken", 2), ("cut", 1)] {
        accepted_only_when_whole(name, without, "Inference").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn equal_results_of_different_commands() {
    accepted_only_when_whole("same", 4, "Inference").await;
}

/// A recorded run read the file with a command, which puts no numbers in front of the lines.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn lines_that_a_command_printed() {
    for protocol in Protocol::BOTH {
        for (file, causes) in [("marks.txt", vec![]), ("mark.py", vec!["Inference"])] {
            let mut steps = good("same");
            steps[4] = one("run_command", json!({"command": "cat", "args": [file]}));
            assert_eq!(
                play("same", protocol, steps).await,
                causes,
                "{protocol:?} {file}"
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_test_with_two_causes() {
    for name in ["fix", "correct"] {
        accepted_only_when_whole(name, 6, "Inference").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_left_the_prompt() {
    accepted_only_when_whole("reread", 11, "NotExercised").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_about_two_source_files() {
    accepted_only_when_whole("survey", 2, "Inference").await;
}

#[test]
fn every_scene_has_a_script() {
    assert!(scenes().keys().all(|name| !good(name).is_empty()));
}
