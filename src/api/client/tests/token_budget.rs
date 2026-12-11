use super::super::resolve_max_tokens;
use crate::test_support::{ENV_LOCK, EnvRestore};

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
fn configured_token_override_stays_within_context_bounds() {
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
