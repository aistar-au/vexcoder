//! Judges the records of real models. No model runs here: `inference/live/README.md` says how a
//! record is made. Each folder of `results` has the records and, in `verdicts.json`, what is wrong
//! with each. A failed run stays in the folder with its cause.

use super::live_judge::{Judge, Scene};
use super::live_record::Record;
use super::live_run::record;
use super::provider::Protocol;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/runtime_contract/inference/live")
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub fn scenes() -> HashMap<String, Scene> {
    serde_json::from_str(&text(&folder().join("scenes.json"))).unwrap()
}

pub fn causes(record: &Value) -> Vec<String> {
    let record = Record::read(&record.to_string());
    let judge = Judge::of(&record, &scenes()[&record.scene]);
    let mut causes: Vec<String> = judge.causes().iter().map(|c| format!("{c:?}")).collect();
    causes.sort();
    causes
}

/// The folders with records: the published results, and one more from `VEX_LIVE_RESULTS`.
fn results() -> Vec<PathBuf> {
    let published = std::fs::read_dir(folder().join("results")).unwrap();
    let mut folders: Vec<PathBuf> = published.map(|entry| entry.unwrap().path()).collect();
    folders.extend(std::env::var_os("VEX_LIVE_RESULTS").map(PathBuf::from));
    folders.sort();
    folders
}

#[test]
fn every_record_has_the_verdict_that_is_published() {
    for folder in results() {
        let verdicts: BTreeMap<String, Vec<String>> =
            serde_json::from_str(&text(&folder.join("verdicts.json"))).unwrap();
        let mut records: Vec<PathBuf> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().ends_with(".record.json"))
            .collect();
        records.sort();
        let judged: BTreeMap<String, Vec<String>> = records
            .iter()
            .map(|path| {
                let name = path.file_name().unwrap().to_string_lossy();
                let record = serde_json::from_str(&text(path)).unwrap();
                (
                    name.trim_end_matches(".record.json").into(),
                    causes(&record),
                )
            })
            .collect();
        assert_eq!(judged, verdicts, "{}", folder.display());
    }
}

/// The judge must notice each kind of fault in a record that is right.
#[test]
fn a_changed_record_is_noticed() {
    let path = folder().join("results/cf25281/broken-1-chat.record.json");
    let right: Value = serde_json::from_str(&text(&path)).unwrap();
    let mut wrong = 0;
    let mut notice = |cause: &str, change: &dyn Fn(&mut Value)| {
        let mut record = right.clone();
        change(&mut record);
        let causes = causes(&record);
        assert!(causes.iter().any(|c| c == cause), "{cause}: {causes:?}");
        wrong += 1;
    };
    let last = right["requests"].as_array().unwrap().len() - 1;
    notice("Parsing", &|r| {
        let answer = r["requests"][0]["response"].as_str().unwrap();
        r["requests"][0]["response"] = json!(answer.replace("read_file", "list_dir"));
    });
    notice("Execution", &|r| {
        r["requests"][0]["changed_files"] = json!(["x"])
    });
    notice("ResultDelivery", &|r| {
        let messages = &mut r["requests"][1]["request"]["messages"];
        messages
            .as_array_mut()
            .unwrap()
            .retain(|m| m["role"] != "tool");
    });
    notice("ContextManagement", &|r| {
        r["requests"][last]["request"]["tools"] = json!([])
    });
    notice("ContextManagement", &|r| {
        let request = &mut r["requests"][last]["request"];
        request.as_object_mut().unwrap().remove("tools");
    });
    notice("Inference", &|r| r["changed"] = json!({}));
    notice("NotExercised", &|r| {
        for request in r["requests"].as_array_mut().unwrap() {
            request.as_object_mut().unwrap().remove("fault");
        }
    });
    assert_eq!(wrong, 7);
}

/// Needs a model server. `inference/live/README.md` has the command.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a model server, takes minutes"]
async fn record_a_task_of_a_real_model() {
    let setting = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let name = setting("LIVE_SCENE");
    let protocol = match setting("LIVE_PROTOCOL").as_str() {
        "chat" => Protocol::ChatCompat,
        "messages" => Protocol::MessagesV1,
        other => panic!("{other} is no protocol"),
    };
    let program = std::env::var("LIVE_PROGRAM").unwrap_or(env!("CARGO_BIN_EXE_vex").into());
    let (server, scene) = (setting("LIVE_SERVER"), &scenes()[&name]);
    let silence = Duration::from_secs(2_400);
    let record = record(&name, scene, protocol, &server, program.as_ref(), silence).await;
    let text = serde_json::to_string_pretty(&record).unwrap();
    std::fs::write(setting("LIVE_RECORD"), text).unwrap();
    println!("{name} {protocol:?}: {:?}", causes(&record));
}
