//! Whether the hard part of a recorded task really happened, and how the runtime dealt with it.

use super::live_judge::{CHANGES, Cause, Judge, Scene};
use super::live_record::{Call, Exchange};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

impl Judge<'_> {
    pub fn hard_part(&mut self, scene: &Scene) {
        if scene.fault {
            self.refused_fault();
        }
        if self.answers.len() < scene.requests {
            self.found(Cause::NotExercised, "too few requests");
        }
        if scene.same_results > 0 {
            self.same_results(scene.same_results);
        }
        let before = self
            .calls
            .iter()
            .take_while(|c| !CHANGES.contains(&&*c.name));
        let searches = before.filter(|c| c.name.contains("search") && c.runs > 0 && !c.failed);
        if searches.count() < scene.searches {
            self.found(Cause::NotExercised, "changed without a search");
        }
        let place = scene.change.as_ref().map(|change| &change.path);
        let done = place.is_some_and(|path| self.record.changed.contains_key(path));
        if let Some(by) = scene.by.as_ref().filter(|_| done) {
            let says = |call: &Call| {
                let word = |value: &Value| value.as_str().map(|word| format!(" {word}"));
                let words = call.input["args"].as_array().into_iter().flatten();
                let words = std::iter::once(&call.input["command"]).chain(words);
                let line = call.name.clone() + &words.filter_map(word).collect::<String>();
                line.contains(by) && call.runs > 0 && !call.failed
            };
            if !self.calls.iter().any(says) {
                self.found(Cause::NotExercised, format!("no change by {by}"));
            }
        }
        let Some(path) = &scene.again else { return };
        let mut reads = self.calls.iter();
        let mut reads = reads
            .by_ref()
            .filter(|c| c.input["path"] == **path && c.runs > 0);
        let (first, second) = (reads.next(), reads.next());
        let gone = first.zip(second).is_some_and(|(first, second)| {
            self.record.requests[second.answer]
                .told(&first.id)
                .is_none()
        });
        let told = second.and_then(|c| self.record.requests.get(c.answer + 1)?.told(&c.id));
        let output = second.and_then(|c| c.output.as_deref()).unwrap_or_default();
        let whole = told.is_some_and(|t| output.lines().all(|line| t.contains(line.trim())));
        if !gone {
            self.found(Cause::NotExercised, "the first result was still there");
        } else if !whole {
            self.found(Cause::ResultDelivery, "the second read has no content");
        }
    }

    /// Different commands gave one result, and the rule against repetition did not take that for
    /// one call made again and again.
    fn same_results(&mut self, wanted: usize) {
        let ran = |c: &&Call| c.name == "run_command" && c.runs > 0;
        let mut commands = HashMap::<_, HashSet<String>>::new();
        for call in self.calls.iter().filter(ran) {
            let same = commands.entry(call.output.as_deref()).or_default();
            same.insert(call.input.to_string());
        }
        let most = commands.values().map(HashSet::len).max().unwrap_or(0);
        let rounds: HashSet<usize> = self.calls.iter().filter(ran).map(|c| c.answer).collect();
        if most < wanted || rounds.len() < 3 {
            self.found(Cause::NotExercised, format!("{most} equal results"));
        }
        let rule = |x: &Exchange| {
            let told = x.request["messages"].to_string();
            told.contains("loop guard") || told.contains("repeated the same")
        };
        if self.record.requests.iter().any(rule) {
            self.found(Cause::Admission, "taken for a repetition");
        }
    }

    /// The call that the recorder damaged was refused, and it changed no file.
    fn refused_fault(&mut self) {
        let requests = &self.record.requests;
        let Some(n) = requests.iter().position(|x| x.fault.is_some()) else {
            return self.found(Cause::NotExercised, "no call was damaged");
        };
        let tool = &requests[n].fault.as_ref().unwrap()["tool"];
        let call = self
            .calls
            .iter()
            .find(|c| c.answer == n && *tool == *c.name);
        let refused = call.is_some_and(|c| c.runs == 0 && c.failed);
        let changed = requests
            .get(n + 1)
            .is_some_and(|x| !x.changed_files.is_empty());
        if !refused || changed {
            self.found(Cause::Admission, "the damaged call was not refused");
        }
    }
}
