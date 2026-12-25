//! Where the words of a text are when no line has the text itself. A model asks for a phrase of its
//! own, and the source has the same words in a name or on two lines.

use aho_corasick::AhoCorasick;
use anyhow::{Context, Result};
use std::cmp::Reverse;
use std::fs;
use std::path::PathBuf;

use super::ToolOperator;

const MOST_PLACES: usize = 10;
const MOST_WORDS: usize = 12;
/// Words that are further apart do not belong together.
const MOST_LINES: usize = 10;

const NOWHERE: &str = "No matches found. This looks for the exact text, and no place has two of its words together. Search for one word.";

/// How many of the words are there, and how many lines after the first one the last one is.
type Rank = (usize, Reverse<usize>);

impl ToolOperator {
    /// The places that have the most words, nearest together. One word is only the text itself.
    pub(super) fn words_instead(&self, text: &str, files: &[PathBuf]) -> Result<Option<String>> {
        let words = words(text);
        if words.len() < 2 {
            return Ok(None);
        }
        let matcher = AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .build(&words)
            .context("Failed to build the matcher for the words")?;
        let (mut best, mut found) = ((2, Reverse(MOST_LINES)), Vec::new());
        for path in files {
            let Ok(content) = fs::read_to_string(path) else {
                continue;
            };
            let (rank, lines) = nearest(&matcher, words.len(), &content);
            if rank.0 > best.0 {
                best = rank;
                found.clear();
            }
            if rank.0 == best.0 {
                let name = self.to_workspace_relative_display(path);
                for last in lines {
                    let first = last - rank.1.0;
                    let line = content.lines().nth(first - 1).unwrap_or_default();
                    found.push((rank.1.0, name.clone(), first, last, line.to_string()));
                }
            }
        }
        if found.is_empty() {
            return Ok(Some(NOWHERE.to_string()));
        }
        found.sort();
        let more = found.len() > MOST_PLACES;
        let mut told = format!(
            "No line has the text \"{text}\". These places have {} of its {} words together:",
            best.0,
            words.len()
        );
        for (_, name, first, last, line) in found.into_iter().take(MOST_PLACES) {
            told += &match first == last {
                true => format!("\n{name}:{first}:{line}"),
                false => format!("\n{name}:{first}-{last}"),
            };
        }
        if more {
            told += &format!("\n(only the first {MOST_PLACES} places, there are more)");
        }
        Ok(Some(told))
    }
}

/// Lower case and once each, without the short ones that are everywhere and without a plural.
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    for word in text.split(|letter: char| !letter.is_alphanumeric()) {
        let word = word.to_lowercase();
        let one = match word.strip_suffix('s') {
            Some(one) if one.len() > 2 && !one.ends_with('s') => one,
            _ => &word,
        };
        let plain = one.len() > 2 && !["the", "and", "for", "with"].contains(&one);
        if plain && !words.iter().any(|known| known == one) && words.len() < MOST_WORDS {
            words.push(one.to_string());
        }
    }
    words
}

/// A word begins after anything that is no letter or digit, and at a capital inside a name.
fn begins_a_word(content: &str, at: usize) -> bool {
    let first = content[at..].chars().next();
    let before = content[..at].chars().next_back();
    !before.is_some_and(char::is_alphanumeric)
        || (first.is_some_and(char::is_uppercase) && before.is_some_and(char::is_lowercase))
}

/// The best rank in a file, with the last line of the first place that has it, or of every such
/// line when one line is enough.
fn nearest(matcher: &AhoCorasick, words: usize, content: &str) -> (Rank, Vec<usize>) {
    let mut seen = vec![0; words];
    let (mut line, mut counted) = (1, 0);
    let (mut best, mut lines) = ((0, Reverse(0)), Vec::new());
    for hit in matcher.find_overlapping_iter(content) {
        let start = hit.start();
        // Hits come in the order of their ends, so a long word can start before the last hit. It is
        // on the same line then.
        if start > counted {
            line += content[counted..start].matches('\n').count();
            counted = start;
        }
        if !begins_a_word(content, start) {
            continue;
        }
        seen[hit.pattern()] = line;
        let near = seen.iter().filter(|&&at| at > 0 && line - at < MOST_LINES);
        let first = near.clone().min().copied().unwrap_or(line);
        let rank = (near.count(), Reverse(line - first));
        if rank > best {
            (best, lines) = (rank, vec![line]);
        } else if rank == best && first == line && lines.last() != Some(&line) {
            lines.push(line);
        }
    }
    (best, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same, slowly: the lines of every word first, then every place.
    fn slowly(words: &[String], content: &str) -> (Rank, Vec<usize>) {
        let has = |line: &str, word: &String| {
            let found = |(at, _): (usize, char)| {
                let same = line[at..]
                    .get(..word.len())
                    .is_some_and(|part| part.eq_ignore_ascii_case(word));
                same && begins_a_word(line, at)
            };
            line.char_indices().any(found)
        };
        let lines: Vec<Vec<bool>> = content
            .lines()
            .map(|line| words.iter().map(|word| has(line, word)).collect())
            .collect();
        let (mut best, mut places) = ((0, Reverse(0)), Vec::new());
        for last in 0..lines.len() {
            for first in last.saturating_sub(MOST_LINES - 1)..=last {
                let run = &lines[first..=last];
                let count = (0..words.len())
                    .filter(|&word| run.iter().any(|line| line[word]))
                    .count();
                let rank = (count, Reverse(last - first));
                if count > 0 && rank > best {
                    (best, places) = (rank, vec![last + 1]);
                } else if count > 0 && rank == best && first == last {
                    places.push(last + 1);
                }
            }
        }
        (best, places)
    }

    #[test]
    fn the_nearest_place_is_the_one_that_a_slow_search_finds() {
        let mut checked = 0;
        for content in [
            include_str!("../../runtime/approval.rs"),
            include_str!("search.rs"),
            include_str!("edit.rs"),
        ] {
            for text in [
                "network access rule",
                "default rules",
                "apply patch prompt once",
                "literal matcher build",
                "path glob error file",
                "no such words anywhere",
            ] {
                let words = words(text);
                let matcher = AhoCorasick::builder()
                    .ascii_case_insensitive(true)
                    .build(&words)
                    .unwrap();
                let found = nearest(&matcher, words.len(), content);
                assert_eq!(found, slowly(&words, content), "{text}");
                checked += found.1.len();
            }
        }
        assert!(checked > 20, "{checked}");
    }

    #[test]
    fn words_of_a_text() {
        let cases: [(&str, &[&str]); 5] = [
            ("the default rules", &["default", "rule"]),
            ("Network access", &["network", "access"]),
            (
                "Capability::Network, Once",
                &["capability", "network", "once"],
            ),
            ("go to it", &[]),
            ("rule rules RULE", &["rule"]),
        ];
        for (text, wanted) in cases {
            assert_eq!(words(text), wanted, "{text}");
        }
    }
}
