//! What a user sees and does in the TUI: the released program in a terminal, with a scripted model.
//! The other tests of the TUI work on its state in this process and see no key and no screen.

use super::provider::Protocol;
use super::readbacks::told;
use super::screen::{ENTER, ESC, Screen};
use super::surfaces::Workspace;
use super::*;
use std::time::Duration;
use vexcoder::app::TaskState;

const NAME: &str = "out.txt";
/// So long that a missing change of the screen is no accident.
const LONG: Duration = Duration::from_secs(3);

async fn space(protocol: Protocol, steps: Vec<Step>) -> Workspace {
    Workspace::new(protocol, &script(steps)).await
}

fn file(space: &Workspace, name: &str) -> Option<String> {
    std::fs::read_to_string(space.dir.path().join(name)).ok()
}

/// The tasks that the program saved in its folder.
fn saved(space: &Workspace) -> Vec<TaskState> {
    let mut folders = vec![space.dir.path().join(".vex/state")];
    let mut tasks = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if let Ok(task) = serde_json::from_slice(&std::fs::read(path).unwrap()) {
                tasks.push(task);
            }
        }
    }
    tasks
}

fn run(id: &'static str, command: &str) -> Call {
    let arguments = json!({"command": command, "shell": true});
    (id, "run_command", arguments.to_string())
}

/// The model has given its last answer, and the screen takes the next request.
async fn answered(screen: &mut Screen, answer: &str) {
    let wanted = |screen: &Screen| screen.shows(answer) && screen.ready();
    screen.until(answer, wanted).await;
}

#[tokio::test]
async fn a_change_waits_for_the_key_and_is_saved() {
    for protocol in Protocol::BOTH {
        let space = space(protocol, vec![calls(vec![write("a")])]).await;
        let mut screen = Screen::start(&space, &[]).await;
        screen.ask("Write the file").await;
        let window = |screen: &Screen| screen.asks_for("write_file");
        screen.until("the permission window", window).await;
        assert_eq!(file(&space, NAME), None);
        assert_eq!(space.provider.request_count(), 1);
        screen.press("1");
        answered(&mut screen, "finished").await;
        assert_eq!(file(&space, NAME).as_deref(), Some("one\n"));
        let requests = space.provider.requests();
        assert_eq!((requests.len(), told(&requests[1]).len()), (2, 1));
        screen.quit().await;
        let [task] = &saved(&space)[..] else {
            panic!("one task");
        };
        assert_eq!(task.changed_files, [std::path::PathBuf::from(NAME)]);
        assert_eq!(task.pulses.len(), 1);
    }
}

#[tokio::test]
async fn a_refused_change_is_not_made_and_the_model_is_told() {
    for protocol in Protocol::BOTH {
        for key in ["3", ESC] {
            let space = space(protocol, vec![calls(vec![write("a")])]).await;
            let mut screen = Screen::start(&space, &[]).await;
            screen.ask("Write the file").await;
            let window = |screen: &Screen| screen.asks_for("write_file");
            screen.until("the permission window", window).await;
            screen.press(key);
            answered(&mut screen, "finished").await;
            assert!(screen.shows("approval denied"), "{}", screen.text());
            assert_eq!(file(&space, NAME), None);
            let [(_, result)] = &told(&space.provider.requests()[1])[..] else {
                panic!("one result");
            };
            assert!(result.contains("denied"), "{result}");
            screen.quit().await;
        }
    }
}

#[tokio::test]
async fn a_command_runs_once_and_its_output_is_the_result() {
    for protocol in Protocol::BOTH {
        let command = "echo ran>>ran.txt && echo 47895";
        let space = space(protocol, vec![calls(vec![run("a", command)])]).await;
        let mut screen = Screen::start(&space, &[]).await;
        screen.ask("Run the script").await;
        let window = |screen: &Screen| screen.asks_for("run_command");
        screen.until("the permission window", window).await;
        assert_eq!(file(&space, "ran.txt"), None);
        screen.press("1");
        answered(&mut screen, "finished").await;
        let expected = if cfg!(windows) { "ran\r\n" } else { "ran\n" };
        assert_eq!(file(&space, "ran.txt").as_deref(), Some(expected));
        let results = told(&space.provider.requests()[1]);
        assert!(results[0].1.contains("47895"), "{results:?}");
        screen.quit().await;
    }
}

const ROWS: &str = include_str!("rows.txt");

/// The first line with the mode and the line for input are on the screen once, whatever its size.
fn whole(screen: &Screen) -> bool {
    let text = screen.text();
    let count = |wanted: fn(&str) -> bool| text.lines().filter(|line| wanted(line)).count();
    let header = count(|line| line.contains("mode:") && line.contains("approval:"));
    header == 1 && count(|line| line.starts_with('>')) == 1
}

#[tokio::test]
async fn a_new_size_while_the_answer_is_written() {
    for protocol in Protocol::BOTH {
        let space = space(protocol, vec![Step::Slow(ROWS)]).await;
        let mut screen = Screen::start(&space, &[]).await;
        screen.ask("Write forty rows").await;
        for (row, columns, rows) in [("5 sheep", 80, 24), ("20 sheep", 140, 50)] {
            screen.until(row, |screen| screen.shows(row)).await;
            assert!(!screen.ready(), "the answer still comes");
            screen.resize(columns, rows);
        }
        answered(&mut screen, "40 sheep").await;
        screen.until("one header and one input", whole).await;
        screen.write("hello").await;
        let typed = |screen: &Screen| {
            screen
                .text()
                .lines()
                .any(|line| line.starts_with("> hello"))
        };
        screen.until("typed letters", typed).await;
        for _ in 0..5 {
            screen.press("\x7f");
        }
        screen
            .until("an empty input", |screen| !screen.shows("hello"))
            .await;
        screen.quit().await;
    }
}

#[tokio::test]
async fn a_task_goes_on_after_the_program_was_ended() {
    for protocol in Protocol::BOTH {
        let answers = vec![Step::Text("The word is heliotrope")];
        let space = space(protocol, answers).await;
        let mut screen = Screen::start(&space, &[]).await;
        screen.ask("Tell me a word").await;
        answered(&mut screen, "heliotrope").await;
        screen.quit().await;
        let mut screen = Screen::start(&space, &["-r"]).await;
        assert!(screen.shows("Tell me a word"), "{}", screen.text());
        screen.ask("Which word was it").await;
        answered(&mut screen, "finished").await;
        // A summary of the task goes with the instructions, and those have a field of their own in
        // the messages protocol.
        let request = space.provider.requests().pop().unwrap();
        let told = format!("{} {}", request["system"], request["messages"]);
        assert!(told.contains("heliotrope"), "{told}");
        screen.quit().await;
        let [task] = &saved(&space)[..] else {
            panic!("one task");
        };
        assert_eq!(task.pulses.len(), 2);
    }
}

/// Known fault: Ctrl+C stops the command, but the pulse never ends and the screen takes no more
/// requests.
#[cfg(unix)]
#[tokio::test]
async fn an_interrupted_command_is_gone_but_the_screen_is_not_ready() {
    let command = "echo $$ > started.txt && sleep 60 && echo ended > ended.txt";
    let space = space(Protocol::ChatCompat, vec![calls(vec![run("a", command)])]).await;
    let mut screen = Screen::start(&space, &[]).await;
    screen.ask("Run the script").await;
    let window = |screen: &Screen| screen.asks_for("run_command");
    screen.until("the permission window", window).await;
    screen.press("1");
    let started = |_: &Screen| file(&space, "started.txt").is_some_and(|text| !text.is_empty());
    screen.until("the start of the command", started).await;
    let id = file(&space, "started.txt").unwrap();
    screen.press(super::screen::CTRL_C);
    let gone = |_: &Screen| {
        let check = std::process::Command::new("kill")
            .args(["-0", id.trim()])
            .stderr(std::process::Stdio::null())
            .status();
        !check.unwrap().success()
    };
    screen.until("the end of the command", gone).await;
    assert_eq!(file(&space, "ended.txt"), None);
    assert!(
        !screen.within(LONG, Screen::ready).await,
        "this fault is gone:\n{}",
        screen.text()
    );
    assert_eq!(space.provider.request_count(), 1);
}

/// Known fault: Enter chooses the command from the list again and again and never sends it. Esc
/// closes the list first.
#[tokio::test]
async fn enter_does_not_send_a_command_from_the_list() {
    let space = space(Protocol::ChatCompat, Vec::new()).await;
    let mut screen = Screen::start(&space, &[]).await;
    screen.write("/quit").await;
    for _ in 0..2 {
        screen.press(ENTER);
        tokio::time::sleep(LONG / 6).await;
    }
    assert_eq!(screen.ended(), None, "this fault is gone");
    screen.press(ESC);
    tokio::time::sleep(LONG / 6).await;
    screen.press(ENTER);
    screen.left().await;
}
