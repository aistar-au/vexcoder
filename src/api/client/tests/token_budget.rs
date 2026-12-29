use super::super::{ApiClient, ServerInfo};
use crate::api::mock_client::MockApiClient;
use crate::test_support::{ENV_LOCK, EnvRestore};
use std::sync::Arc;

/// Output limit of a request behind a prompt of `prompt` tokens. The profile asks for 4,096.
fn output(window: u32, prompt: usize) -> usize {
    let client = ApiClient::new_mock(Arc::new(MockApiClient::new(vec![])));
    let client = client.with_read_profile(crate::config::ReadProfile {
        context_tokens: Some(window as usize),
        ..Default::default()
    });
    client.set_server_info(ServerInfo {
        n_ctx: window,
        ..ServerInfo::default()
    });
    let budget = client.budget();
    budget.reply_limit(prompt, client.requested_output())
}

/// The props server reports the length of a chat prompt only when it is asked to. Without it the
/// budget counts too few tokens.
#[test]
fn local_chat_stream_asks_for_the_length_of_the_prompt() {
    let mut body = serde_json::Map::new();
    super::super::apply_local_chat_compat_stream_flags(&mut body);
    assert_eq!(
        body["stream_options"],
        serde_json::json!({ "include_usage": true })
    );
}

#[test]
fn output_limit_is_the_free_room_up_to_the_profile() {
    let guard = ENV_LOCK.blocking_lock();
    let _restore = EnvRestore::capture(&guard, "VEX_MAX_TOKENS");
    guard.remove_var("VEX_MAX_TOKENS");
    for (window, prompt, limit) in [
        (8_192, 0, 4_096),
        (8_192, 5_000, 2_680),
        (8_192, 6_656, 1_024),
        (131_072, 100_000, 4_096),
        (131_072, 118_784, 4_096),
    ] {
        assert_eq!(output(window, prompt), limit, "{window} {prompt}");
    }
}

#[test]
fn configured_token_override_stays_within_context_bounds() {
    let guard = ENV_LOCK.blocking_lock();
    let _restore = EnvRestore::capture(&guard, "VEX_MAX_TOKENS");
    guard.set_var("VEX_MAX_TOKENS", "1024");
    assert_eq!(output(8_192, 0), 1_024);
    guard.set_var("VEX_MAX_TOKENS", "8192");
    assert_eq!(output(8_192, 0), 7_680);
    guard.set_var("VEX_MAX_TOKENS", "42");
    assert_eq!(output(8_192, 0), 128);
}

use super::super::resolve_max_tokens;

#[test]
fn advertised_context_limits_tokens_to_three_quarters() {
    let guard = ENV_LOCK.blocking_lock();
    let _restore = EnvRestore::capture(&guard, "VEX_MAX_TOKENS");
    guard.remove_var("VEX_MAX_TOKENS");
    for (context, ceiling) in [
        (8192, 6144),
        (65536, 49152),
        (131072, 98304),
        (u32::MAX, 3221225471),
    ] {
        assert_eq!(resolve_max_tokens(u32::MAX, context), ceiling);
    }
    assert_eq!(resolve_max_tokens(1024, 8192), 1024);
    assert_eq!(resolve_max_tokens(u32::MAX, 0), 16384);
}

#[test]
fn remote_token_override_stays_within_context_bounds() {
    let guard = ENV_LOCK.blocking_lock();
    let _restore = EnvRestore::capture(&guard, "VEX_MAX_TOKENS");
    guard.set_var("VEX_MAX_TOKENS", "1024");
    assert_eq!(resolve_max_tokens(4096, 8192), 1024);
    guard.set_var("VEX_MAX_TOKENS", "8192");
    assert_eq!(resolve_max_tokens(4096, 8192), 6144);
    guard.set_var("VEX_MAX_TOKENS", "42");
    assert_eq!(resolve_max_tokens(4096, 8192), 128);
    assert_eq!(resolve_max_tokens(4096, 127), 42);
}
