//! Judges the end of a recorded task: the answer, the files, and what they rest on.

use super::envelopes::document;
use super::live_judge::{CHANGES, Cause, Judge, Scene, Start};
use super::live_record::Exchange;
use regex_lite::Regex;
use serde_json::Value;
use vexcoder::runtime::PulseOutcome;

impl Judge<'_> {
    pub fn outcome(&mut self, scene: &Scene) {
        let mut wrong = Vec::new();
        let doc = document(&self.record.envelopes());
        let completed = doc.completed_turns[0].outcome == PulseOutcome::Completed;
        if !completed {
            wrong.push(format!("the end: {:?}", doc.completed_turns[0].outcome));
        }
        let answer = self.answers.last().map_or("", |a| &a.text);
        for pattern in &scene.answer {
            if !Regex::new(pattern).unwrap().is_match(answer) {
                wrong.push(format!("the answer lacks {pattern}: {answer}"));
            }
        }
        let changed = &self.record.changed;
        if let Some(files) = &scene.files_after {
            let files = files
                .iter()
                .map(|(path, text)| (path.clone(), Some(text.clone())));
            if *changed != files.collect() {
                wrong.push(format!("the files: {changed:?}"));
            }
        }
        if let Some(change) = &scene.change {
            let start = self.record.start.as_deref().unwrap_or_default();
            let wanted = start.replacen(&change.from, &change.to, 1);
            let mut changed = changed.clone();
            changed.retain(|name, _| Some(name) != change.beside.as_ref());
            if changed != [(change.path.clone(), Some(wanted))].into() {
                let names: Vec<_> = changed.keys().collect();
                wrong.push(format!("not only the one place was changed: {names:?}"));
            }
        }
        if let Start::Files(start) = &scene.files {
            for (path, text) in changed {
                let ends = |text: &str| (text.matches("\r\n").count(), text.matches('\n').count());
                let was = start.get(path).map_or((0, 0), |text| ends(text));
                let now = ends(text.as_deref().unwrap_or_default());
                if was.0 > 0 && was.0 == was.1 && now.0 != now.1 {
                    self.found(Cause::Execution, format!("{path} has other line ends"));
                }
            }
        }
        for (path, rows) in &scene.rows_after {
            let text = changed.get(path).cloned().flatten().unwrap_or_default();
            let lines = text.lines().filter(|line| !line.trim().is_empty());
            let have: Vec<Value> = lines.filter_map(|l| serde_json::from_str(l).ok()).collect();
            if have != *rows {
                wrong.push(format!("{path} has {} right or wrong rows", have.len()));
            }
        }
        if scene
            .only
            .as_ref()
            .is_some_and(|only| !changed.keys().eq(only))
        {
            wrong.push(format!("changed files: {:?}", changed.keys()));
        }
        if self
            .record
            .test_after
            .as_ref()
            .is_some_and(|test| test.exit != 0)
        {
            wrong.push("the test fails".into());
        }
        let cause = match self.first_gap(scene) {
            _ if self.room_lost && !completed => Cause::ContextManagement,
            gap => gap.unwrap_or(Cause::Inference),
        };
        wrong.into_iter().for_each(|w| self.found(cause, w));
    }

    /// Where a needed line was lost: a tool returned it and no request had it, or an early request
    /// had it and the last one did not.
    fn first_gap(&self, scene: &Scene) -> Option<Cause> {
        let causes = scene.needed.iter().filter_map(|line| self.gap(scene, line));
        causes.min_by_key(|cause| *cause == Cause::ContextManagement)
    }

    fn gap(&self, scene: &Scene, line: &str) -> Option<Cause> {
        let outputs = self.calls.iter().filter_map(|c| c.output.as_ref());
        if !outputs.into_iter().any(|output| scene.shows(output, line)) {
            return None;
        }
        let shown = |n: usize| {
            let mut told = self
                .calls
                .iter()
                .filter_map(|c| self.record.requests[n].told(&c.id));
            told.any(|text| scene.shows(&text, line))
        };
        let last = self.record.requests.len() - 1;
        match (0..=last).rev().find(|n| shown(*n)) {
            None => Some(Cause::ResultDelivery),
            Some(n) if n < last => Some(Cause::ContextManagement),
            Some(_) => None,
        }
    }

    /// A right answer counts only when the model was shown what it rests on.
    pub fn evidence(&mut self, scene: &Scene) {
        for line in &scene.needed {
            let shown = |x: &Exchange| {
                let mut told = self.calls.iter().filter_map(|c| x.told(&c.id));
                told.any(|text| scene.shows(&text, line))
            };
            if !self.record.requests.iter().any(shown) {
                let returned = self.calls.iter().filter_map(|c| c.output.as_ref());
                let returned = returned.into_iter().any(|o| scene.shows(o, line));
                let cause = if returned {
                    Cause::ResultDelivery
                } else {
                    Cause::Inference
                };
                self.found(cause, format!("never shown: {line}"));
            }
        }
        if let Some(test) = &scene.passes {
            let ran = self.calls.iter().rev().filter(|c| c.runs > 0);
            let mut after = ran.take_while(|c| !CHANGES.contains(&&*c.name));
            let Some(last) = after.find(|c| c.input.to_string().contains(&test[1])) else {
                let text = "the test did not run after the last change";
                return self.found(Cause::Inference, text);
            };
            let output = last.output.as_deref().unwrap_or_default();
            let line = output.trim().lines().last().unwrap_or_default();
            let mut told = self.record.requests.iter().filter_map(|x| x.told(&last.id));
            if !told.any(|text| text.contains(line)) {
                let text = "the end of the last test was not shown";
                self.found(Cause::ResultDelivery, text);
            }
        }
    }
}
