use vexcoder::batch_mode::{BatchRunOpts, build_batch_runtime};
use vexcoder::config::{Config, HookOnFail, HookTrigger, HttpHookConfig};

#[test]
fn plan_06_bootstrap() {
    let temp = tempfile::tempdir().unwrap();
    let mut config = Config::default_for_tui();
    config.working_dir = temp.path().to_owned();
    config.http_hooks.push(HttpHookConfig {
        trigger: HookTrigger::PreTool,
        tool: "write_file".into(),
        url: "https://example.invalid/approval".into(),
        on_fail: HookOnFail::Abort,
    });
    let error = build_batch_runtime(&config, "task".into(), BatchRunOpts::default())
        .err()
        .expect("a mandatory HTTP hook cannot be silently omitted in batch");
    assert!(error.to_string().contains("mandatory HTTP hook"));
    config.http_hooks[0].on_fail = HookOnFail::Warn;
    let (_, ctx, _) = build_batch_runtime(&config, "task".into(), BatchRunOpts::default()).unwrap();
    assert!(!ctx.is_undo_enabled());
}
