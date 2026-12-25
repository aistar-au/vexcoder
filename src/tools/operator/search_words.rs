//! Where the words of a text are when no line has the text itself. A model asks for a phrase of its
//! own, and the source has the same words in a name or on two lines.

use aho_corasick::AhoCorasick;
use anyhow::{Context, Result};
use std::cmp::Reverse;
use std::path::Path;

use super::ToolOperator;
use crate::tools::scan::{Lines, Window, line, windows};
use crate::tools::source::stable;

const MOST_PLACES: usize = 10;
const MOST_WORDS: usize = 12;
/// Words that are further apart do not belong together.
const MOST_LINES: usize = 10;

const NOWHERE: &str = "No matches found. This looks for the exact text, and no place has two of its words together. Search for one word.";

/// How many of the words are there, and how many lines after the first one the last one is.
type Rank = (usize, Reverse<usize>);

impl ToolOperator {
    /// The places that have the most words, nearest together. One word is only the text itself.
    pub(super) fn words_instead(
        &self,
        text: &str,
        root: &Path,
        path_glob: Option<&str>,
    ) -> Result<Option<String>> {
        let words = words(text);
        if words.len() < 2 {
            return Ok(None);
        }
        let matcher = AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .build(&words)
            .context("Failed to build the matcher for the words")?;
        let go_on = || self.go_on();
        let (mut best, mut found) = (2, Vec::new());
        self.visit(root, path_glob, &mut |path| {
            let nearest = stable(&path, |file| {
                let mut nearest = Nearest::new(&matcher, &words);
                windows(file, nearest.keep, &go_on, &mut |window| {
                    nearest.see(&window);
                    Ok(true)
                })?;
                Ok(nearest)
            });
            self.go_on()?;
            // A file that cannot be read or is no text has no places.
            let Ok(nearest) = nearest else {
                return Ok(true);
            };
            let (count, Reverse(apart)) = nearest.best;
            if count < best {
                return Ok(true);
            }
            if count > best {
                best = count;
                found.clear();
            }
            let name = self.to_workspace_relative_display(&path);
            for last in nearest.lines {
                found.push((apart, name.clone(), last - apart, last, path.clone()));
            }
            // No more than these are told.
            found.sort();
            found.truncate(MOST_PLACES + 1);
            Ok(true)
        })?;
        if found.is_empty() {
            return Ok(Some(NOWHERE.to_string()));
        }
        let more = found.len() > MOST_PLACES;
        let mut told = format!(
            "No line has the text \"{text}\". These places have {best} of its {} words together:",
            words.len()
        );
        for (_, name, first, last, path) in found.into_iter().take(MOST_PLACES) {
            told += &match first == last {
                true => {
                    let line = line(&path, first, &go_on)?;
                    format!("\n{name}:{first}:{line}")
                }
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

/// The best rank in a file, with the last line of the first place that has it, or of the first such
/// lines when one line is enough.
struct Nearest<'a> {
    matcher: &'a AhoCorasick,
    /// Bytes that go along to the next piece: a word, and the letter before it.
    keep: usize,
    seen: Vec<usize>,
    lines_before: Lines,
    best: Rank,
    lines: Vec<usize>,
}

impl<'a> Nearest<'a> {
    fn new(matcher: &'a AhoCorasick, words: &[String]) -> Self {
        Self {
            matcher,
            keep: words.iter().map(String::len).max().unwrap_or(0) + 4,
            seen: vec![0; words.len()],
            lines_before: Lines::default(),
            best: (0, Reverse(0)),
            lines: Vec::new(),
        }
    }

    fn see(&mut self, window: &Window<'_>) {
        for hit in self.matcher.find_overlapping_iter(window.text) {
            let start = hit.start();
            if hit.end() <= window.new || !begins_a_word(window.text, start) {
                continue;
            }
            // Hits come in the order of their ends, so a long word can start before the last hit.
            // It is on the same line then.
            let line = self.lines_before.at(window, start);
            self.seen[hit.pattern()] = line;
            let near = self.seen.iter();
            let near = near.filter(|&&at| at > 0 && line - at < MOST_LINES);
            let first = near.clone().min().copied().unwrap_or(line);
            let rank = (near.count(), Reverse(line - first));
            if rank > self.best {
                (self.best, self.lines) = (rank, vec![line]);
            } else if rank == self.best
                && first == line
                && self.lines.last() != Some(&line)
                && self.lines.len() <= MOST_PLACES
            {
                self.lines.push(line);
            }
        }
        self.lines_before.at(window, window.text.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::scan::Pieces;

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
                let wanted = slowly(&words, content);
                let shown = wanted.1.len().min(MOST_PLACES + 1);
                // As if the file came in pieces of these sizes.
                for piece in [1, 7, 64, content.len()] {
                    let mut nearest = Nearest::new(&matcher, &words);
                    let mut file = Pieces(content.as_bytes(), piece);
                    windows(&mut file, nearest.keep, &|| Ok(()), &mut |window| {
                        nearest.see(&window);
                        Ok(true)
                    })
                    .unwrap();
                    assert_eq!(nearest.best, wanted.0, "{text}");
                    assert_eq!(nearest.lines, wanted.1[..shown], "{text}");
                }
                checked += shown;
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
