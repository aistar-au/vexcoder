use super::*;

#[test]
fn non_slash_input_routes_model_pulse() {
    let mut mode = TuiMode::new();
    let mut ctx = setup_ctx();
    mode.on_user_input("describe the open issues".to_string(), &mut ctx);
    assert!(mode.is_pulse_in_progress());
}

#[test]
fn edit_command_passes_bare_instruction_to_pulse_and_blocks_reentry() {
    let mut mode = TuiMode::new();
    let mut ctx = setup_ctx();
    mode.on_user_input("/edit refactor the parser".to_string(), &mut ctx);
    assert_eq!(mode.last_turn_input.as_deref(), Some("refactor the parser"));

    let mut mode2 = TuiMode::new();
    let mut ctx2 = setup_ctx();
    mode2.active_edit_loop = Some(EditLoop::new("task-existing".to_string()));
    mode2.begin_turn_capture("placeholder".to_string());
    mode2.on_user_input("/edit add more tests".to_string(), &mut ctx2);
    assert!(
        mode2
            .history_lines()
            .iter()
            .any(|l| l.contains("[edit loop already active"))
    );
}

#[test]
fn run_command_does_not_start_model_pulse() {
    let mut mode = TuiMode::new();
    let mut ctx = setup_ctx();
    mode.on_user_input(successful_run_input(), &mut ctx);
    assert!(!mode.is_pulse_in_progress());
    assert!(mode.active_edit_loop.is_none());
    assert!(mode.history_lines().iter().any(|l| l.contains("[run]")));
}

#[test]
fn tui_commands_renders_all_registered_commands() {
    let mut mode = TuiMode::new();
    let mut ctx = setup_ctx();
    mode.on_user_input("/commands".to_string(), &mut ctx);
    let lines = mode.history_lines();
    for cmd in ["/edit", "/run", "/memory", "/init", "/context"] {
        assert!(
            lines.iter().any(|l| l.contains(cmd)),
            "missing {cmd} from /commands output"
        );
    }
}

#[tokio::test]
async fn context_command_renders_without_model_turn() {
    let mut mode = TuiMode::new();
    let mut ctx = setup_ctx();
    mode.on_user_input("/context".to_string(), &mut ctx);
    assert!(!mode.is_pulse_in_progress());
    let lines = mode.history_lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("~") || l.contains("tokens") || l.contains("context")),
        "context output must include token info; lines: {lines:?}"
    );
}

#[tokio::test]
async fn context_command_renders_session_instruction_manifest() {
    let mut mode = TuiMode::new();
    mode.instruction_manifest = vec![
        crate::runtime::project_instructions::InstructionSource {
            path: std::path::PathBuf::from("AGENTS.md"),
            included: true,
            estimated_tokens: 12,
        },
        crate::runtime::project_instructions::InstructionSource {
            path: std::path::PathBuf::from("crate/AGENTS.md"),
            included: false,
            estimated_tokens: 8000,
        },
    ];
    let mut ctx = setup_ctx();
    mode.on_user_input("/context".to_string(), &mut ctx);
    let lines = mode.history_lines();
    assert!(
        lines.iter().any(|line| line.contains("loaded")
            && line.contains("AGENTS.md")
            && line.contains("12")),
        "session-start included file must appear; lines: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| {
            line.contains("skipped") && line.contains("crate/AGENTS.md") && line.contains("8000")
        }),
        "session-start skipped file must appear; lines: {lines:?}"
    );
}

/// The list names what a request has, and what can be added is named apart.
#[tokio::test]
async fn tools_command_lists_the_tools_of_the_next_request() {
    let mut mode = TuiMode::new();
    let mut ctx = setup_ctx();
    let listed = |mode: &TuiMode| {
        let lines = mode.history_lines();
        let at = lines.iter().rposition(|line| line == "[tools]").unwrap();
        lines[at..].join("\n")
    };
    mode.on_user_input("/tools".to_string(), &mut ctx);
    let before = listed(&mode);
    assert!(before.contains("  read_file "), "{before}");
    assert!(!before.contains("  compare_records "), "{before}");
    assert!(
        before.contains("[tools] add with /tools add: compare_records"),
        "{before}"
    );
    mode.on_user_input("/tools add compare_records".to_string(), &mut ctx);
    mode.on_user_input("/tools".to_string(), &mut ctx);
    let after = listed(&mode);
    assert!(after.contains("  compare_records "), "{after}");
    assert!(!after.contains("/tools add:"), "{after}");
}

/// The real command, with a change that Git reports: what changes with Git comes after the files.
#[tokio::test(flavor = "multi_thread")]
async fn a_review_begins_with_the_block_of_the_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let mut run = std::process::Command::new("git");
        let run = run.args(args).current_dir(dir.path()).output().unwrap();
        assert!(run.status.success(), "{args:?}");
    };
    let file = dir.path().join("a.rs");
    std::fs::write(&file, "fn one() {}\n").unwrap();
    std::fs::write(dir.path().join("b.txt"), "old\n").unwrap();
    git(&["init", "-q"]);
    git(&["add", "."]);
    let name = ["-c", "user.name=T", "-c", "user.email=t@example.invalid"];
    git(&[&name[..], &["commit", "-qm", "one"]].concat());
    let review = |input: &str| {
        let mut mode = TuiMode::new();
        mode.working_dir = dir.path().to_path_buf();
        mode.context_assembler.include_git_context = true;
        mode.on_user_input(input.to_string(), &mut setup_ctx());
        let block = mode.last_assembled_context.as_ref();
        let block = block.map(|all| mode.context_assembler.render_shared_prefix(all));
        (mode.last_turn_input.clone().unwrap(), block)
    };
    let input = "/review --files *.rs look closely";
    let (calm, block) = review(input);
    std::fs::write(dir.path().join("b.txt"), "new\n").unwrap();
    let (changed, same) = review(input);
    assert_eq!(block, same);
    let block = block.unwrap();
    assert!(block.contains("fn one() {}"));
    for prompt in [&calm, &changed] {
        assert!(prompt.starts_with(&block), "{prompt}");
        assert_eq!(prompt.matches("fn one() {}").count(), 1);
        assert_eq!(prompt.matches("### Git status").count(), 1);
        assert!(prompt.contains("[review files] matched: a.rs"));
    }
    assert!(changed.contains(" M b.txt") && !calm.contains("b.txt"));
    // The plain command reviews the diff, and the diff is in the prompt once.
    let (first, block) = review("/review look at a.rs closely");
    std::fs::write(dir.path().join("b.txt"), "newer\n").unwrap();
    let (second, same) = review("/review look at a.rs closely");
    assert_eq!(block, same);
    let block = block.unwrap();
    assert!(block.starts_with("## Context\n") && block.contains("fn one() {}"));
    for (prompt, line) in [(&first, "+new\n"), (&second, "+newer\n")] {
        assert!(prompt.starts_with(&block), "{prompt}");
        assert_eq!(prompt.matches(line).count(), 1, "{prompt}");
        assert!(prompt.ends_with("look at a.rs closely\n"), "{prompt}");
    }
}
