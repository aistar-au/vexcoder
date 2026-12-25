//! What `run_command` is asked to start. A call in a form that cannot be started is refused, and
//! the model is shown the form that can. Vexcoder never moves a text into a shell by itself.
use super::routing::required_tool_string;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// Read before the approval and again to start it.
#[derive(Debug, PartialEq)]
pub(super) struct ProgramCall<'a> {
    pub(super) program: &'a str,
    pub(super) args: Vec<String>,
    pub(super) shell: bool,
}

impl<'a> ProgramCall<'a> {
    pub(super) fn read(input: &'a Value) -> Result<Self> {
        let program = required_tool_string(input, "run_command", "command")?;
        let shell = match input.get("shell") {
            None => false,
            Some(value) => value
                .as_bool()
                .context("run_command needs \"shell\" as true or false")?,
        };
        let args = match input.get("args") {
            None => None,
            Some(value) => Some(
                serde_json::from_value::<Vec<String>>(value.clone())
                    .context("run_command needs \"args\" as a list of texts")?,
            ),
        };
        let given = args.as_deref().unwrap_or_default();
        if shell && args.is_some() {
            bail!(
                "run_command takes \"args\" or \"shell\", not both{}",
                as_written_right(program, given)
            );
        }
        // Only a path of a program may have a space, and only with its arguments apart.
        let is_path = args.is_some() && program.contains(std::path::is_separator);
        if !shell && !is_path && program.contains(char::is_whitespace) {
            if let Some(tool) = git_tool_that_reads(program) {
                bail!(
                    "\"{}\" is not a program name. Use {tool} for this. It needs no command.",
                    start_of(program)
                );
            }
            bail!(
                "\"{}\" is not a program name. Send the program as \"command\" and the rest as \"args\", or set \"shell\" to true{}",
                start_of(program),
                as_written_right(program, given)
            );
        }
        Ok(Self {
            program,
            args: args.unwrap_or_default(),
            shell,
        })
    }
}

/// The tool with the same result as a Git line. The written form would need an approval.
fn git_tool_that_reads(line: &str) -> Option<&'static str> {
    let mut words = line.split_whitespace();
    if words.next()? != "git" || line.contains(['|', '&', ';', '<', '>', '$', '`']) {
        return None;
    }
    match words.next()? {
        "status" => Some("git_status"),
        "diff" => Some("git_diff"),
        "log" => Some("git_log"),
        "show" => Some("git_show"),
        _ => None,
    }
}

const LONGEST_NAME: usize = 80;
const LONGEST_FORM: usize = 400;

fn start_of(program: &str) -> String {
    match program.char_indices().nth(LONGEST_NAME) {
        Some((end, _)) => format!("{}…", &program[..end]),
        None => program.to_string(),
    }
}

/// The same call in the form that starts, where its parts leave no doubt.
fn as_written_right(program: &str, args: &[String]) -> String {
    let form = written_right(program, args).map(|form| form.to_string());
    match form.filter(|form| form.len() <= LONGEST_FORM) {
        Some(form) => format!(". Write it as {form}"),
        None => String::new(),
    }
}

fn written_right(program: &str, args: &[String]) -> Option<Value> {
    let for_a_shell = |c: char| "|&;<>()$`\"'\\*?[]{}~#=!\r\n".contains(c);
    let joins = |arg: &String| {
        let sign = |c: char| "|&;<>".contains(c);
        arg.contains(sign) && arg.chars().all(|c| sign(c) || c.is_ascii_digit())
    };
    if !program.contains(for_a_shell) && !args.iter().any(joins) {
        let mut words = program.split_whitespace().map(String::from);
        let name = words.next()?;
        let args: Vec<_> = words.chain(args.iter().cloned()).collect();
        return Some(json!({"command": name, "args": args}));
    }
    // One line needs no quotes only where every argument is one word.
    let one_word = |arg: &String| {
        !arg.is_empty() && !arg.contains(|c: char| c.is_whitespace() || "\"'\\`$*?".contains(c))
    };
    args.iter().all(one_word).then(|| {
        let line: Vec<_> = std::iter::once(program)
            .chain(args.iter().map(String::as_str))
            .collect();
        json!({"command": line.join(" "), "shell": true})
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(call: Value) -> String {
        ProgramCall::read(&call).unwrap_err().to_string()
    }

    /// The form in the refusal, which has to be one that is accepted.
    fn shown(call: Value) -> Option<Value> {
        let text = refusal(call);
        let form = serde_json::from_str(text.split_once(". Write it as ")?.1).unwrap();
        ProgramCall::read(&form).unwrap();
        Some(form)
    }

    #[test]
    fn a_refusal_shows_the_call_in_a_form_that_starts() {
        for (sent, form) in [
            (
                json!({"command": "git apply change.patch"}),
                json!({"command": "git", "args": ["apply", "change.patch"]}),
            ),
            (
                json!({"command": "git apply", "args": ["change.patch"]}),
                json!({"command": "git", "args": ["apply", "change.patch"]}),
            ),
            (
                json!({"command": "bash", "args": ["-c", "git apply change.patch"], "shell": true}),
                json!({"command": "bash", "args": ["-c", "git apply change.patch"]}),
            ),
            (
                json!({"command": "cat", "args": [">", "change.patch"], "shell": true}),
                json!({"command": "cat > change.patch", "shell": true}),
            ),
            (
                json!({"command": "cargo test 2>&1 | tail"}),
                json!({"command": "cargo test 2>&1 | tail", "shell": true}),
            ),
            (
                json!({"command": "git commit -m \"two words\""}),
                json!({"command": "git commit -m \"two words\"", "shell": true}),
            ),
            (
                json!({"command": "ls", "args": [], "shell": true}),
                json!({"command": "ls", "args": []}),
            ),
        ] {
            assert_eq!(shown(sent.clone()), Some(form), "{sent}");
        }
    }

    /// The written form needs an approval. In 16 recorded sessions the model sent it at once,
    /// for a result that a Git tool gives without one.
    #[test]
    fn a_git_line_that_only_reads_leads_to_the_git_tool() {
        for (sent, tool) in [
            (json!({"command": "git log --oneline -n 2"}), "git_log"),
            (json!({"command": "git log", "args": []}), "git_log"),
            (
                json!({"command": "git show", "args": ["HEAD:a.txt"]}),
                "git_show",
            ),
            (json!({"command": "git status"}), "git_status"),
            (json!({"command": "git diff --cached"}), "git_diff"),
        ] {
            let text = refusal(sent);
            let wanted =
                format!("is not a program name. Use {tool} for this. It needs no command.");
            assert!(text.ends_with(&wanted), "{text}");
        }
        for line in [
            "git logs",
            "git log | head",
            "git restore a.txt",
            "gitk log",
        ] {
            assert!(
                !refusal(json!({ "command": line })).contains("Use git_"),
                "{line}"
            );
        }
    }

    #[test]
    fn a_call_with_doubtful_or_long_parts_gets_the_rule_alone() {
        let quoted = json!({"command": "echo $A", "args": ["two words"], "shell": true});
        assert_eq!(shown(quoted), None);
        let long = json!({"command": format!("echo {}", "ä ".repeat(300))});
        assert_eq!(shown(long.clone()), None);
        let text = refusal(long);
        assert!(
            text.len() < 400 && text.contains("…\" is not a program name"),
            "{text}"
        );
    }

    #[test]
    fn a_path_with_a_space_starts_when_its_arguments_are_apart() {
        let call = json!({"command": "/opt/my tools/check", "args": ["-v"]});
        let read = ProgramCall::read(&call).unwrap();
        assert_eq!(read.program, "/opt/my tools/check");
        assert!(refusal(json!({"command": "/opt/my tools/check"})).contains("not a program name"));
    }
}
