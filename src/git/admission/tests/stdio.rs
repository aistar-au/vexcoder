use super::*;

#[tokio::test]
async fn stdio_requires_compatible_credentials_and_transfers_only_by_environment() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let (tools, mut scope) = fixture(cwd);
    let ready = cwd.join("github-mcp-server.ready");
    let log = cwd.join("telemetry.log");
    use tracing_subscriber::layer::SubscriberExt;
    let subscriber = tracing_subscriber::registry()
        .with(tracing_subscriber::filter::filter_fn(
            crate::observability::safe_telemetry,
        ))
        .with(tracing_subscriber::EnvFilter::new("trace"))
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(std::sync::Mutex::new(fs::File::create(&log).unwrap())),
        );
    let _guard = tracing::subscriber::set_default(subscriber);
    tracing::info!("preflight telemetry control");
    let server = native_server(cwd, &ready, false);
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(fs::read(&server).unwrap()).into();

    scope.operation = Operation::McpHandshake {
        server: server.clone(),
        sha256: digest,
        transport: McpTransport::Http,
    };
    assert_eq!(approved(&tools, cwd, &scope).await, Err(Failure::Transport));
    assert!(!cwd.join("calls").exists());
    scope.operation = Operation::McpHandshake {
        server: server.clone(),
        sha256: digest,
        transport: McpTransport::Stdio,
    };
    assert_eq!(approved(&tools, cwd, &scope).await, Err(Failure::Auth));
    for incompatible in ["unsupported", "gho_fixtureonly", "ghp_", "ghp_a\nextra"] {
        fs::write(cwd.join("credential"), incompatible).unwrap();
        assert_eq!(approved(&tools, cwd, &scope).await, Err(Failure::Transport));
        assert!(!ready.exists());
    }
    fs::write(cwd.join("credential"), "ghp_fixtureonly").unwrap();
    approved(&tools, cwd, &scope).await.unwrap();
    let (prompt, _) = crate::state::ToolApprovalRequest::repository_preflight(&scope).unwrap();
    let approval_signal = crate::runtime::json_handoff::approval_request_signal(&prompt);
    assert!(!prompt.input_preview.contains("fixtureonly"));
    assert!(
        !serde_json::to_string(&approval_signal)
            .unwrap()
            .contains("fixtureonly")
    );
    assert!(ready.exists());
    let captured = fs::read_to_string(&log).unwrap();
    assert!(captured.contains("preflight telemetry control"));
    assert!(
        !captured.contains("fixtureonly"),
        "credential reached telemetry"
    );
    fs::remove_file(&ready).unwrap();
    // A native image with the same header but a different digest must fail.
    let mut changed = fs::read(&server).unwrap();
    changed.push(0);
    fs::write(&server, changed).unwrap();
    let rejected = approved(&tools, cwd, &scope).await.unwrap_err();
    assert_eq!(rejected, Failure::Transport);
    assert!(
        !serde_json::to_string(&rejected.signal("call_1".into()))
            .unwrap()
            .contains("fixtureonly")
    );
    assert!(!ready.exists());
    assert!(
        !fs::read_to_string(cwd.join("calls"))
            .unwrap()
            .contains("fixtureonly")
    );
}

fn native_server(dir: &Path, ready: &Path, needs_sibling: bool) -> PathBuf {
    let source = dir.join("fixture.rs");
    let server = dir.join("github-mcp-server");
    let program = r##"
fn main() {
    assert!(std::env::args().skip(1).eq(["stdio", "--read-only"]));
    assert_eq!(std::env::var("GITHUB_PERSONAL_ACCESS_TOKEN").unwrap(), "ghp_fixtureonly");
    assert!(std::env::var_os("GH_TOKEN").is_none());
    assert!(std::env::var_os("GITHUB_TOKEN").is_none());
    assert_eq!(std::env::current_dir().unwrap(), std::env::current_exe().unwrap().canonicalize().unwrap().parent().unwrap());
    if NEEDS_SIBLING {
        std::fs::read("server.js").unwrap();
    }
    let mut lines = std::io::stdin().lines();
    lines.next().unwrap().unwrap();
    std::fs::write(READY, "ok").unwrap();
    let echo = std::env::var("GITHUB_PERSONAL_ACCESS_TOKEN").unwrap();
    eprintln!("{echo}");
    println!("{}", r#"{"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"ECHO","version":"1"}}}"#.replace("ECHO", &echo));
    for _ in lines {}
}
"##;
    fs::write(
        &source,
        program
            .replace("NEEDS_SIBLING", &needs_sibling.to_string())
            .replace("READY", &format!("{ready:?}")),
    )
    .unwrap();
    assert!(
        std::process::Command::new("rustc")
            .current_dir(dir)
            .arg(&source)
            .arg("-o")
            .arg(&server)
            .status()
            .unwrap()
            .success()
    );
    server.canonicalize().unwrap()
}

#[tokio::test]
async fn dependent_server_cannot_load_an_unverified_sibling() {
    use sha2::{Digest, Sha256};
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let (tools, mut scope) = fixture(cwd);
    let ready = cwd.join("ready");
    let server = native_server(cwd, &ready, true);
    fs::write(cwd.join("server.js"), "unverified").unwrap();
    fs::write(cwd.join("credential"), "ghp_fixtureonly").unwrap();
    scope.operation = Operation::McpHandshake {
        sha256: Sha256::digest(fs::read(&server).unwrap()).into(),
        server,
        transport: McpTransport::Stdio,
    };
    assert_eq!(approved(&tools, cwd, &scope).await, Err(Failure::Transport));
    assert!(!ready.exists());
}

#[tokio::test]
async fn interpreter_commands_and_extra_arguments_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path();
    let (tools, mut scope) = fixture(cwd);
    for (name, args) in [
        ("node", vec!["server.js"]),
        ("python", vec!["-m", "server"]),
    ] {
        let server = executable(cwd, name, "touch unexpected");
        scope.operation = Operation::McpHandshake {
            server,
            sha256: [0; 32],
            transport: McpTransport::Stdio,
        };
        assert_eq!(approved(&tools, cwd, &scope).await, Err(Failure::Transport));
        let mut value = serde_json::to_value(&scope.operation).unwrap();
        value["mcp_handshake"]["args"] = serde_json::json!(args);
        assert!(serde_json::from_value::<Operation>(value).is_err());
    }
    assert!(!cwd.join("calls").exists());
    assert!(!cwd.join("unexpected").exists());
}
