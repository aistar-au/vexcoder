//! A hook that the user set up may stop a call. Headless must ask it too.
use super::*;
use surfaces::{LIMIT, TASK, Workspace};

#[tokio::test(flavor = "multi_thread")]
async fn headless_asks_the_http_hook() {
    // Nothing listens there, so the hook fails, and a failed hook with `abort` stops the call.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", closed.local_addr().unwrap());
    drop(closed);
    let hook = format!(
        "[[http_hooks]]\ntrigger = \"pre_tool\"\ntool = \"write_file\"\nurl = \"{url}\"\non_fail = \"abort\"\n"
    );
    for protocol in Protocol::BOTH {
        let space = Workspace::new(protocol, &script(vec![calls(vec![write("p1")])])).await;
        let user = space.dir.path().join("user/vex");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("config.toml"), &hook).unwrap();
        let mut command = space.program();
        command.env("XDG_CONFIG_HOME", space.dir.path().join("user"));
        command.args(["-f", "-p", TASK, "-m", "jsonl", "exec"]);
        let output = tokio::time::timeout(LIMIT, command.output()).await;
        output.expect("headless did not end").unwrap();
        let run = space.finish(Vec::new());
        assert_eq!(run.file, None, "the hook did not stop the call");
        assert!(run.requests[1].to_string().contains("http_hook"));
    }
}
