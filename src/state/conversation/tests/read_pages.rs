//! What the model sees of a file after the prompt had no room for all of it, through the code that
//! records a result and the code that admits the request.
use super::*;
use crate::api::client::ServerInfo;
use crate::config::SearchConfig;
use crate::state::conversation::tools::routing::call_tool_routing_with_config;
use std::fs;

struct Reader {
    _dir: TempDir,
    manager: ConversationManager,
    path: String,
    calls: usize,
}

impl Reader {
    fn new(path: &str, text: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
        let client = crate::api::mock_client::MockApiClient::new(vec![]);
        let client = ApiClient::new_mock(Arc::new(client));
        client.set_server_info(ServerInfo {
            n_ctx: 8_192,
            ..ServerInfo::default()
        });
        let files = ToolOperator::new(dir.path().to_path_buf());
        Self {
            _dir: dir,
            manager: ConversationManager::new(client, files),
            path: path.into(),
            calls: 0,
        }
    }

    /// Reads from `offset`, as a call of the model does. Gives the number of the call.
    fn read(&mut self, offset: usize, limit: usize) -> String {
        self.calls += 1;
        let id = format!("call_{}", self.calls);
        let input = json!({ "path": self.path, "offset": offset, "limit": limit });
        let room = max_read_chars(false, &input);
        let config = SearchConfig::default();
        let files = &self.manager.tool_operator;
        let result = call_tool_routing_with_config(files, "read_file", &input, &config, room);
        let most = resolve_history_limits(false).max_tool_result_history_chars;
        let content = self
            .manager
            .history_for_call(&id, "read_file", &input, &result, true, most);
        let call = ContentBlock::ToolUse {
            id: id.clone(),
            name: "read_file".into(),
            input,
            metadata: None,
        };
        let result = ContentBlock::ToolResult {
            tool_use_id: id.clone(),
            content,
            is_error: false,
        };
        for (role, block) in [("assistant", call), ("user", result)] {
            self.manager.api_messages.push(ApiMessage {
                role: role.into(),
                content: Content::Blocks(vec![block]),
                cache_hint: None,
            });
        }
        id
    }

    fn seen(&self, id: &str) -> String {
        let blocks = self
            .manager
            .api_messages
            .iter()
            .filter_map(|m| match &m.content {
                Content::Blocks(blocks) => Some(blocks),
                Content::Text(_) => None,
            });
        let mut results = blocks.flatten().filter_map(|block| match block {
            ContentBlock::ToolResult {
                tool_use_id,
                content,
                ..
            } if tool_use_id == id => Some(content.clone()),
            _ => None,
        });
        results.next().unwrap()
    }
}

/// The numbered lines of a result.
fn lines(text: &str) -> Vec<(usize, String)> {
    let numbered = text.lines().filter_map(|line| line.split_once('\t'));
    let numbered = numbered.filter_map(|(n, line)| Some((n.trim().parse().ok()?, line.into())));
    numbered.collect()
}

fn next_offset(text: &str) -> Option<usize> {
    let (_, rest) = text.split_once(", next offset ")?;
    rest.split_once(')')?.0.parse().ok()
}

#[test]
fn a_part_that_is_shortened_keeps_whole_lines_and_moves_the_next_offset_back() {
    let line = |n: usize| match n % 7 {
        0 => format!("\tlet sentinel_{n} = \"...[9 chars omitted]...\";"),
        1 => String::new(),
        _ => format!("let sentinel_{n} = {};", "ä".repeat(n % 11)),
    };
    let source: Vec<String> = (1..=1_600).map(line).collect();
    for (name, ends) in [
        ("a.rs".to_string(), "\n"),
        (
            format!(
                "{}/a.rs",
                "long_folder_name/".repeat(9).trim_end_matches('/')
            ),
            "\r\n",
        ),
    ] {
        let mut reader = Reader::new(&name, &source.join(ends));
        for chars in [1_200, 600, 300] {
            let id = reader.read(101, 40);
            let whole = lines(&reader.seen(&id));
            assert!(whole.len() > 20, "{}", whole.len());
            reader.manager.shorten_new_results(0, chars);
            let text = reader.seen(&id);
            assert!(text.chars().count() <= chars, "{chars}: {text}");
            let shown = lines(&text);
            assert!(
                !shown.is_empty() && shown.len() < whole.len(),
                "{chars}: {text}"
            );
            assert_eq!(shown, whole[..shown.len()], "{chars}: {text}");
            let last = 100 + shown.len();
            assert_eq!(next_offset(&text), Some(last + 1), "{chars}: {text}");
            assert!(
                text.contains(&format!("lines 101-{last} of 1600")),
                "{text}"
            );
        }
    }
}

#[test]
fn shortened_parts_lead_to_every_line_through_the_admission() {
    let source: Vec<String> = (1..=90)
        .map(|n| format!("let sentinel_{n} = {n};"))
        .collect();
    let calls = |words: usize| {
        let mut reader = Reader::new("a.rs", &source.join("\n"));
        let (mut offset, mut seen) = (1, Vec::new());
        loop {
            reader.manager.api_messages = vec![ApiMessage {
                role: "user".into(),
                content: Content::Text("word ".repeat(words)),
                cache_hint: None,
            }];
            let id = reader.read(offset, 60);
            reader.manager.admit_request(0, 0).unwrap();
            let text = reader.seen(&id);
            seen.extend(lines(&text).into_iter().map(|(_, line)| line));
            let Some(next) = next_offset(&text) else {
                break;
            };
            assert!(next > offset, "{text}");
            offset = next;
        }
        assert_eq!(seen, source, "{words}");
        reader.calls
    };
    // Room for the whole part, then only for 1,200, 600 and 300 characters of it.
    let all = [100, 3_700, 3_900, 4_100].map(calls);
    assert!(all.is_sorted_by(|a, b| a < b), "{all:?}");
}

#[test]
fn a_line_that_does_not_fit_is_called_a_part_of_a_line() {
    let mut reader = Reader::new("wide.rs", &format!("// {}\nlast", "é".repeat(20_000)));
    let id = reader.read(1, 2);
    for chars in [usize::MAX, 1_200, 600, 300] {
        reader.manager.shorten_new_results(0, chars);
        let text = reader.seen(&id);
        assert!(text.chars().count() <= chars, "{text}");
        assert!(text.contains("only a part of line 1 of 2"), "{text}");
        assert!(!text.contains("showing lines 1-1"), "{text}");
        let left = text.matches('é').count();
        let told = text
            .split_once("...[")
            .unwrap()
            .1
            .split_once(' ')
            .unwrap()
            .0;
        // The number of the line and the two slashes are at the front, which stays.
        assert_eq!(told.parse::<usize>().unwrap(), 20_000 - left, "{text}");
    }
}

/// A shorter view must not make a text look unique that the model may have seen twice.
#[test]
fn an_edit_needs_a_place_that_is_still_shown_and_was_seen_once() {
    let mut source: Vec<String> = (1..=60)
        .map(|n| format!("let value_{n} = {n}; // {n}"))
        .collect();
    (source[1], source[34]) = ("same();".into(), "same();".into());
    let text = source.join("\n");
    // Both places were in the longer part, one of them is still shown.
    let mut reader = Reader::new("a.rs", &text);
    reader.read(1, 40);
    reader.manager.shorten_new_results(0, 600);
    let edit = |reader: &Reader| {
        reader
            .manager
            .tool_operator
            .edit_file("a.rs", "same();", "x();")
    };
    assert!(
        edit(&reader)
            .unwrap_err()
            .to_string()
            .contains("must be unique")
    );
    // One place was in the longer part, and it is no longer shown.
    let mut reader = Reader::new("a.rs", &text);
    reader.read(10, 40);
    reader.manager.shorten_new_results(0, 600);
    assert!(
        edit(&reader)
            .unwrap_err()
            .to_string()
            .contains("must be unique")
    );
    // One place, and it is shown.
    let mut reader = Reader::new("a.rs", &text);
    reader.read(30, 20);
    assert_eq!(edit(&reader).unwrap(), 35);
}
