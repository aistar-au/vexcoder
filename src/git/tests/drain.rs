use super::*;

#[tokio::test]
async fn plan_12_cleanup_git_drains_after_the_caller_leaves() {
    use tokio::time::{sleep, timeout};

    let tmp = tempdir().unwrap();
    let cwd = tmp.path();
    let child = Command::new("sh")
        .current_dir(cwd)
        .args(["-c", "trap 'dd if=/dev/zero bs=1024 count=128 2>/dev/null && echo drained > receipt; exit 0' TERM; touch ready; while :; do sleep 1; done"])
        .process_group(0)
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let request = tokio::spawn(collect(child, Duration::from_secs(30)));
    let wait_for = |name: &'static str| async move {
        timeout(Duration::from_secs(5), async {
            while !cwd.join(name).exists() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
    };
    wait_for("ready").await.unwrap();
    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    wait_for("receipt")
        .await
        .expect("the stop handler could not drain stdout");
    assert_eq!(
        std::fs::read_to_string(cwd.join("receipt")).unwrap(),
        "drained\n"
    );
}
