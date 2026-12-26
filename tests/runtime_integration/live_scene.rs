//! The tasks for a real model, as `inference/live/scenes.json` holds them.

use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// A task: what the model has to be shown, what it has to answer, and the files at the end.
#[derive(Deserialize)]
pub struct Scene {
    pub task: String,
    pub files: Start,
    #[serde(default)]
    pub needed: Vec<String>,
    /// The needed lines as a command prints them, for scenes whose lines are given by number.
    pub printed: Option<String>,
    #[serde(default)]
    pub answer: Vec<String>,
    pub files_after: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub rows_after: BTreeMap<String, Vec<Value>>,
    pub only: Option<Vec<String>>,
    /// The command of the test that has to run after the last change.
    pub passes: Option<Vec<String>>,
    /// The file that has to be read again after its first result has left the prompt.
    pub again: Option<String>,
    /// The fewest requests that make the task what it is.
    #[serde(default)]
    pub requests: usize,
    /// So many different commands have to give the same result.
    #[serde(default)]
    pub same_results: usize,
    /// The one place that has to be changed, in a source that is too long to be read whole.
    pub change: Option<Change>,
    /// What the call that makes the change has to say: its tool, or the words of its command.
    pub by: Option<String>,
    /// So many searches have to come before the first change.
    #[serde(default)]
    pub searches: usize,
    #[serde(default)]
    pub fault: bool,
    pub max_tokens: Option<u64>,
}

impl Scene {
    pub fn shows(&self, text: &str, line: &str) -> bool {
        // Only the expected printed block varies with the writer's line endings.
        // Leave the recorded output and the independent file checks untouched.
        text.contains(line)
            || self.printed.as_ref().is_some_and(|lines| {
                text.contains(lines) || text.contains(&lines.replace('\n', "\r\n"))
            })
    }
}

/// `from` is in the file once. It becomes `to`, and every other byte stays.
#[derive(Deserialize)]
pub struct Change {
    pub path: String,
    pub from: String,
    pub to: String,
    /// A file that the task has the model write beside it.
    pub beside: Option<String>,
}

/// The files that the task starts with.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Start {
    Files(BTreeMap<String, String>),
    /// `"source"`: the source of this repository.
    Source(String),
}

#[test]
fn printed_evidence_requires_the_complete_ordered_block() {
    let scene = &super::live::scenes()["same"];
    let line = &scene.needed[0];
    for separator in ["\n", "\r\n"] {
        let printed = ["red", "green", "blue", "white"].join(separator);
        assert!(scene.shows(&printed, line), "{printed:?}");
        let reordered = ["red", "blue", "green", "white"].join(separator);
        assert!(!scene.shows(&reordered, line));
        assert!(!scene.shows(&printed.replace("green", ""), line));
    }
    assert!(!scene.shows("red\r\ngreen\nblue\r\nwhite", line));
}
