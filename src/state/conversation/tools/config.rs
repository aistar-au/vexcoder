pub(super) fn read_file_max_lines() -> usize {
    if let Some(explicit) = std::env::var("VEX_READ_FILE_MAX_LINES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        return explicit;
    }

    let max_tokens: usize = std::env::var("VEX_MAX_TOKENS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4096);
    let budget_lines = max_tokens / 200;
    budget_lines.clamp(50, 10_000)
}

pub(super) fn write_file_diff_preferred_above_lines() -> usize {
    std::env::var("VEX_DIFF_PREFERRED_ABOVE_LINES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .map(|v| v.clamp(10, 10_000))
        .unwrap_or(200)
}

pub(super) fn write_file_max_lines() -> usize {
    std::env::var("VEX_WRITE_FILE_MAX_LINES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .map(|v| v.clamp(10, 10_000))
        .unwrap_or(500)
}
