//! Finding text and changing one place, in the source of this program.
//!
//! The expected result never comes from the code under test: a search is held against a plain
//! `contains` on every line, and an edit against the file put together again by hand.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use vexcoder::tools::ToolOperator;

/// 288 lines, with one line in it that is there six times.
const SMALL: &str = "src/runtime/approval.rs";
const LARGE: &str = "src/state/conversation/send_message.rs";

/// Texts that mean something else to a pattern than to a reader, and some that do not.
const TEXTS: [&str; 16] = [
    "Capability::Network",
    "PolicyAction::Prompt(ApprovalScope::Once),",
    "fn new(",
    "Vec<(usize, &str)>",
    "[a-z]",
    ".*",
    "$",
    "^",
    "\\n",
    "|",
    "||",
    "{}",
    "??",
    "fn is_binary_content(bytes: &[u8]) -> bool {",
    "é",
    "no line of the source has this text",
];

struct Source {
    dir: TempDir,
    files: BTreeMap<String, String>,
}

// The fixture keys and the search output both use repository-relative names.
fn repo_name(path: &Path) -> String {
    path.to_str().unwrap().replace('\\', "/")
}

impl Source {
    /// A copy, so that an edit cannot reach the real one.
    fn copy() -> Self {
        let dir = TempDir::new().unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (mut folders, mut files) = (vec![root.join("src")], BTreeMap::new());
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|end| end == "rs") {
                    let name = path.strip_prefix(root).unwrap();
                    let copy = dir.path().join(name);
                    fs::create_dir_all(copy.parent().unwrap()).unwrap();
                    fs::copy(&path, copy).unwrap();
                    files.insert(repo_name(name), fs::read_to_string(&path).unwrap());
                }
            }
        }
        assert!(files.len() > 100, "the source is not here");
        Self { dir, files }
    }

    fn tools(&self) -> ToolOperator {
        ToolOperator::new(self.path().to_path_buf())
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Case counts only when the text has a capital.
    fn lines_with(&self, text: &str) -> BTreeSet<(String, usize, String)> {
        let any_case = !text.chars().any(char::is_uppercase);
        let has = |line: &str| match any_case {
            true => line.to_lowercase().contains(&text.to_lowercase()),
            false => line.contains(text),
        };
        let lines = self.files.iter().flat_map(|(name, content)| {
            let lines = content.lines().enumerate();
            lines.map(move |(at, line)| (name.clone(), at + 1, line.to_string()))
        });
        lines.filter(|(_, _, line)| has(line)).collect()
    }
}

#[test]
fn both_searches_find_exactly_the_lines_with_the_text() {
    let source = Source::copy();
    let tools = source.tools();
    for text in TEXTS {
        let wanted = source.lines_with(text);
        let name = |file: PathBuf| {
            let file = file.strip_prefix(source.path()).unwrap_or(&file);
            repo_name(file)
        };
        let found = tools.search_content(text, None).unwrap();
        let count = found.len();
        let found: BTreeSet<_> = found
            .into_iter()
            .map(|hit| (name(hit.file), hit.line_number, hit.line_text))
            .collect();
        assert_eq!(found, wanted, "search_content {text:?}");
        assert_eq!(
            count,
            wanted.len(),
            "search_content {text:?} names a line twice"
        );

        let found = tools.search_files(text, None, 200).unwrap();
        let wanted: BTreeSet<_> = wanted
            .iter()
            .map(|(file, at, line)| format!("{file}:{at}:{line}"))
            .collect();
        let found: Vec<_> = found.split('\n').collect();
        match wanted.len() {
            0 => {
                let told = ["No matches found.", "No line has the text "];
                assert!(told.iter().any(|t| found[0].starts_with(t)), "{found:?}");
            }
            n if n <= 200 => {
                let found: BTreeSet<_> = found.into_iter().map(String::from).collect();
                assert_eq!(found, wanted, "search_files {text:?}");
            }
            _ => {
                assert_eq!(found.len(), 201, "search_files {text:?}");
                assert!(found[..200].iter().all(|line| wanted.contains(*line)));
                assert!(found[200].contains("there are more"), "{}", found[200]);
            }
        }
    }
}

/// The fewest whole lines around line `at` that are in the file only once.
fn only_once(lines: &[&str], at: usize) -> Option<(usize, usize)> {
    let content = lines.concat();
    (0..40).find_map(|pad| {
        let (from, to) = (at.saturating_sub(pad), (at + pad + 1).min(lines.len()));
        let text = lines[from..to].concat();
        let first = content.find(&text)?;
        let again = content[first + 1..].contains(&text);
        (!again && !text.trim().is_empty()).then_some((from, to))
    })
}

#[test]
fn every_line_of_a_file_can_be_changed_and_nothing_else_changes() {
    let source = Source::copy();
    let tools = source.tools();
    for name in [SMALL, LARGE] {
        let content = &source.files[name];
        let lines: Vec<_> = content.split_inclusive('\n').collect();
        for at in 0..lines.len() {
            let (from, to) = only_once(&lines, at).expect("no line needs more than 40 around it");
            let old = lines[from..to].concat();
            let new = [
                &lines[from..at].concat(),
                "// new\n",
                &lines[at + 1..to].concat(),
            ]
            .concat();
            assert_eq!(tools.edit_file(name, &old, &new).unwrap(), from + 1);
            let wanted = [&lines[..at].concat(), "// new\n", &lines[at + 1..].concat()].concat();
            let now = fs::read_to_string(source.path().join(name)).unwrap();
            assert!(now == wanted, "{name}, line {}", at + 1);
            fs::write(source.path().join(name), content).unwrap();
        }
    }
}

/// Nothing was read here, so nothing can say which of the places is meant.
#[test]
fn a_line_that_is_there_more_than_once_is_refused_with_its_places() {
    let source = Source::copy();
    let tools = source.tools();
    let content = &source.files[SMALL];
    let mut places: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (at, line) in content.lines().enumerate() {
        places.entry(line).or_default().push(at + 1);
    }
    let mut refused = 0;
    for (line, places) in places
        .iter()
        .filter(|(line, at)| at.len() > 1 && line.len() > 20)
    {
        if content.matches(line).count() != places.len() {
            continue;
        }
        let error = tools.edit_file(SMALL, line, "").unwrap_err().to_string();
        assert!(
            error.contains(&format!("{} times", places.len())),
            "{error}"
        );
        assert!(error.contains(&places[0].to_string()), "{error}");
        refused += 1;
    }
    assert!(refused > 3, "only {refused} lines were tried");
    let now = fs::read_to_string(source.path().join(SMALL)).unwrap();
    assert!(now == *content, "a refused edit changed the file");
}

fn median(mut run: impl FnMut()) -> Duration {
    let mut times: Vec<_> = (0..21)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed()
        })
        .collect();
    times.sort();
    times[times.len() / 2]
}

/// `cargo test --release --test source_edits -- --ignored --nocapture`
#[test]
#[ignore = "prints times, which say nothing in a debug build or on a busy machine"]
fn how_long_they_take() {
    let source = Source::copy();
    let tools = source.tools();
    let bytes: usize = source.files.values().map(String::len).sum();
    println!("source: {} files, {} KB", source.files.len(), bytes / 1024);
    for text in [
        "Capability::Network",
        "fn new(",
        "no line of the source has this text",
    ] {
        let files = median(|| drop(tools.search_files(text, None, 200).unwrap()));
        let content = median(|| drop(tools.search_content(text, None).unwrap()));
        println!("{text:?}: search_files {files:?}, search_content {content:?}");
    }
    let huge = source.files[LARGE].repeat(24);
    fs::write(source.path().join("src/huge.rs"), &huge).unwrap();
    let end = "\n// the only line like this\n";
    fs::write(source.path().join("src/huge.rs"), huge.clone() + end).unwrap();
    for (name, old) in [
        (SMALL, "            Capability::Network,\n"),
        ("src/huge.rs", "// the only line like this\n"),
    ] {
        let size = fs::metadata(source.path().join(name)).unwrap().len();
        let mut forth = true;
        let time = median(|| {
            let (from, to) = if forth {
                (old, "// new\n")
            } else {
                ("// new\n", old)
            };
            tools.edit_file(name, from, to).unwrap();
            forth = !forth;
        });
        println!("edit_file, {} KB: {time:?}", size / 1024);
        // The 21 edits, an odd number, left the new line there.
        let mut forth = false;
        let time = median(|| {
            let old = old.trim_end();
            let (from, to) = if forth {
                (old, "// new")
            } else {
                ("// new", old)
            };
            let patch = format!("@@ -1 +1 @@\n-{from}\n+{to}\n");
            let pending = tools.propose_patch(name, &patch).unwrap();
            tools.apply_patch(pending).unwrap();
            forth = !forth;
        });
        println!("apply_patch, {} KB: {time:?}", size / 1024);
    }
}

/// For `real_edits.py`: what a patch that a model wrote would make of its file. Nothing is written
/// to the project, and `proposed` is only there when the program takes the patch.
#[test]
fn preview_of_a_live_patch() {
    let Some(case) = std::env::var_os("EDIT_CASE").map(PathBuf::from) else {
        return;
    };
    let text = fs::read(case.join("case.json")).unwrap();
    let asked: serde_json::Value = serde_json::from_slice(&text).unwrap();
    let word = |name: &str| asked[name].as_str().unwrap();
    let file = Path::new(word("root")).join(word("path"));
    let before = fs::read(&file).unwrap();
    let _ = fs::remove_file(case.join("proposed"));
    let tools = ToolOperator::new(word("root").into());
    match tools.propose_patch(word("path"), word("patch")) {
        Ok(pending) => {
            assert_eq!(pending.path, file.canonicalize().unwrap());
            fs::write(case.join("proposed"), pending.new_content).unwrap();
        }
        Err(error) => fs::write(case.join("refused.txt"), format!("{error:#}")).unwrap(),
    }
    assert_eq!(fs::read(&file).unwrap(), before);
}
