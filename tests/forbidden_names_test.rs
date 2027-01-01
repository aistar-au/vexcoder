//! What `scripts/check_forbidden_names.sh` rejects, allows and skips.

fn prepare_forbidden_names_fixture() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    for dir in [
        "TASKS",
        "adr",
        "docs/src",
        ".github/agents",
        "src/prompts",
        "tests",
        "scripts",
        ".github/workflows",
        "models",
    ] {
        std::fs::create_dir_all(temp.path().join(dir)).unwrap();
    }
    for file in [".gitignore", "AGENTS.md", "CONTRIBUTING.md", "Makefile"] {
        std::fs::write(temp.path().join(file), "\n").unwrap();
    }
    temp
}

fn forbidden_names_shell() -> std::path::PathBuf {
    if cfg!(windows) {
        for var in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = std::env::var_os(var) {
                let root = std::path::PathBuf::from(root);
                for candidate in [
                    root.join("Git").join("bin").join("bash.exe"),
                    root.join("Git").join("usr").join("bin").join("bash.exe"),
                ] {
                    if candidate.is_file() {
                        return candidate;
                    }
                }
            }
        }
    }

    std::path::PathBuf::from("bash")
}

fn windows_ripgrep_binary() -> Option<std::path::PathBuf> {
    if !cfg!(windows) {
        return None;
    }

    if let Ok(output) = std::process::Command::new("where").arg("rg.exe").output()
        && output.status.success()
        && let Some(path) = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
    {
        return Some(std::path::PathBuf::from(path));
    }

    [
        std::env::var_os("CARGO_HOME")
            .map(std::path::PathBuf::from)
            .map(|root| root.join("bin").join("rg.exe")),
        std::env::var_os("USERPROFILE")
            .map(std::path::PathBuf::from)
            .map(|root| root.join(".cargo").join("bin").join("rg.exe")),
    ]
    .into_iter()
    .flatten()
    .find(|path| path.is_file())
}

fn run_forbidden_names_check(repo_root: &std::path::Path) -> std::process::Output {
    let script = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scripts/check_forbidden_names.sh");
    let mut command = std::process::Command::new(forbidden_names_shell());
    command.arg(script).current_dir(repo_root);

    if let Some(rg_binary) = windows_ripgrep_binary() {
        command.env("VEX_RG_BIN", rg_binary.to_string_lossy().replace('\\', "/"));
    }

    command.output().unwrap()
}

fn forbidden_prompt_content() -> String {
    String::from_utf8(vec![
        0x67, 0x6f, 0x6f, 0x67, 0x6c, 0x65, 0x2d, 0x62, 0x72, 0x61, 0x6e, 0x64, 0x65, 0x64, 0x20,
        0x70, 0x72, 0x6f, 0x6d, 0x70, 0x74, 0x20, 0x74, 0x65, 0x78, 0x74, 0x0a,
    ])
    .unwrap()
}
fn forbidden_model_filename() -> String {
    String::from_utf8(vec![
        0x71, 0x77, 0x65, 0x6e, 0x2d, 0x63, 0x6f, 0x64, 0x65, 0x72, 0x2e, 0x74, 0x6f, 0x6d, 0x6c,
    ])
    .unwrap()
}
fn allowlisted_setup_workflow_content() -> String {
    "name: Hosted Agent Setup Checks\njobs:\n  hosted-agent-setup-checks:\n    runs-on: ubuntu-latest\n".to_string()
}
fn allowlisted_agent_profile_content() -> String {
    String::from_utf8(vec![
        0x2d, 0x2d, 0x2d, 0x0a, 0x6d, 0x6f, 0x64, 0x65, 0x6c, 0x3a, 0x20, 0x22, 0x43, 0x6c, 0x61,
        0x75, 0x64, 0x65, 0x20, 0x4f, 0x70, 0x75, 0x73, 0x20, 0x34, 0x2e, 0x36, 0x22, 0x0a, 0x2d,
        0x2d, 0x2d, 0x0a, 0x55, 0x73, 0x65, 0x20, 0x74, 0x68, 0x65, 0x20, 0x72, 0x65, 0x70, 0x6f,
        0x73, 0x69, 0x74, 0x6f, 0x72, 0x79, 0x2d, 0x6c, 0x65, 0x76, 0x65, 0x6c, 0x20, 0x63, 0x6f,
        0x64, 0x69, 0x6e, 0x67, 0x20, 0x61, 0x67, 0x65, 0x6e, 0x74, 0x20, 0x70, 0x72, 0x6f, 0x66,
        0x69, 0x6c, 0x65, 0x2e, 0x0a,
    ])
    .unwrap()
}

#[test]
fn forbidden_names_check_blocks_violations_and_allows_allowlisted_files() {
    let temp = prepare_forbidden_names_fixture();
    std::fs::write(
        temp.path().join("src/prompts/coder_system.txt"),
        forbidden_prompt_content(),
    )
    .unwrap();
    let out = run_forbidden_names_check(temp.path());
    assert!(
        !out.status.success(),
        "must fail on forbidden prompt content"
    );
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("src/prompts/coder_system.txt"),
        "must report the offending file: {text}"
    );

    let temp2 = prepare_forbidden_names_fixture();
    let fname = forbidden_model_filename();
    std::fs::write(
        temp2.path().join("models").join(&fname),
        "name = \"api-structured\"\n",
    )
    .unwrap();
    let out2 = run_forbidden_names_check(temp2.path());
    assert!(
        !out2.status.success(),
        "must fail on forbidden model filename"
    );

    let temp3 = prepare_forbidden_names_fixture();
    std::fs::write(
        temp3
            .path()
            .join(".github/workflows/hosted-agent-setup-checks.yml"),
        allowlisted_setup_workflow_content(),
    )
    .unwrap();
    std::fs::write(
        temp3
            .path()
            .join(".github/agents/vexcoder-ui-parity-orchestrator.agent.md"),
        allowlisted_agent_profile_content(),
    )
    .unwrap();
    let out3 = run_forbidden_names_check(temp3.path());
    let text3 = format!(
        "{}{}",
        String::from_utf8_lossy(&out3.stdout),
        String::from_utf8_lossy(&out3.stderr)
    );
    assert!(
        out3.status.success(),
        "allowlisted files must pass: {text3}"
    );
}

/// Runs the check with no ripgrep to be found, so the Python fallback scans.
fn run_forbidden_names_fallback(repo_root: &std::path::Path) -> std::process::Output {
    let script = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scripts/check_forbidden_names.sh");
    let mut command = std::process::Command::new(forbidden_names_shell());
    command.arg(script).current_dir(repo_root);
    command.env("VEX_RG_BIN", "no-such-rg");
    // A machine may have an `rg.exe` too. A named ripgrep that is missing must not pick it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let shims = repo_root.join("shims");
        std::fs::create_dir_all(&shims).unwrap();
        let shim = shims.join("rg.exe");
        std::fs::write(&shim, "#!/bin/sh\necho used-rg.exe\n").unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let dirs = std::iter::once(shims).chain(std::env::split_paths(&path));
        command.env("PATH", std::env::join_paths(dirs).unwrap());
    }
    command.output().unwrap()
}

#[test]
fn forbidden_names_fallback_reads_binary_files_as_ripgrep_does() {
    // One listed word with a byte in it that is not text. Dropping that byte would make the word.
    let broken = [0x64, 0xff, 0x65, 0x61, 0x64, 0x0a];
    let temp = prepare_forbidden_names_fixture();
    let mut binary = b"PK\x03\x04\x14\x00".to_vec();
    binary.extend_from_slice(&broken);
    std::fs::write(temp.path().join("tests/fixture.zip"), binary).unwrap();
    std::fs::write(temp.path().join("tests/malformed.txt"), broken).unwrap();
    let out = run_forbidden_names_fallback(temp.path());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.contains("used-rg.exe"), "{text}");
    assert!(!text.contains("tests/fixture.zip"), "{text}");
    assert!(!text.contains("tests/malformed.txt"), "{text}");
    assert!(out.status.success(), "{text}");

    // A text file is still read, also with a byte in it that is not text.
    let note = [0x64, 0x65, 0x61, 0x64, 0x20, 0xff, 0x0a];
    std::fs::write(temp.path().join("tests/note.txt"), note).unwrap();
    let out = run_forbidden_names_fallback(temp.path());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("tests/note.txt:1:"), "{text}");
}
