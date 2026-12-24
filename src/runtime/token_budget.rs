//! How much of the model's window a request may use. The only place that decides it.

/// Used for a local server that does not say how large its window is.
pub(crate) const LOCAL_WINDOW: usize = 8_192;
/// The same for other endpoints. They refuse a prompt that is too long.
pub(crate) const REMOTE_WINDOW: usize = 131_072;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelBudget {
    pub window: usize,
    /// The window comes from the server or from the setting. It is not an assumption.
    pub known: bool,
    /// Always kept free for reasoning, calls and answer together.
    pub output: usize,
    /// The longest prompt: `prompt + output + margin <= window`.
    pub prompt: usize,
}

impl ModelBudget {
    /// `reported` is 0 when the server names no window. A setting can lower it, never raise it.
    pub(crate) fn resolve(
        reported: usize,
        setting: Option<usize>,
        assumed: usize,
        requested_output: usize,
    ) -> Self {
        let window = match (reported, setting) {
            (0, setting) => setting.unwrap_or(assumed),
            (known, setting) => known.min(setting.unwrap_or(known)),
        };
        let output = requested_output.min((window / 8).max(256));
        Self {
            window,
            known: reported > 0 || setting.is_some(),
            output,
            prompt: window.saturating_sub(output + margin(window)),
        }
    }

    /// The output limit of one request: all free room, up to what the profile asks for.
    pub(crate) fn reply_limit(&self, prompt: usize, requested_output: usize) -> usize {
        let free = self.window.saturating_sub(prompt + margin(self.window));
        requested_output.min(free).max(self.output)
    }
}

/// Room for what the local count does not see.
fn margin(window: usize) -> usize {
    window / 16
}

/// Tokens of the model for one locally counted token.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TokenRatio(Option<f64>);

impl TokenRatio {
    pub(crate) const UNKNOWN: Self = Self(None);

    /// The first answer sets it. Later it only grows, so that the limit does not move back
    /// and forth.
    pub(crate) fn observe(&mut self, reported: u64, counted: usize) {
        if reported > 0 && counted > 0 {
            let seen = (reported as f64 / counted as f64).clamp(0.5, 3.0);
            self.0 = Some(self.0.map_or(seen, |known| known.max(seen)));
        }
    }

    pub(crate) fn model_tokens(self, counted: usize) -> usize {
        (counted as f64 * self.0.unwrap_or(1.0)).ceil() as usize
    }

    pub(crate) fn counted_tokens(self, model: usize) -> usize {
        (model as f64 / self.0.unwrap_or(1.0)) as usize
    }
}

/// A server's refusal that says how long the prompt and the window are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
pub(crate) struct ContextExceeded {
    pub n_prompt_tokens: u64,
    pub n_ctx: u32,
}

impl ContextExceeded {
    pub(crate) fn from_body(body: &str) -> Option<Self> {
        let root: serde_json::Value = serde_json::from_str(body).ok()?;
        serde_json::from_value(root.get("error")?.clone()).ok()
    }
}

impl std::fmt::Display for ContextExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the prompt has {} tokens and the window {}",
            self.n_prompt_tokens, self.n_ctx
        )
    }
}

impl std::error::Error for ContextExceeded {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_08_budget_follows_the_window() {
        for (window, output, prompt) in [
            (4_096, 512, 3_328),
            (8_192, 1_024, 6_656),
            (16_384, 2_048, 13_312),
            (32_768, 4_096, 26_624),
            (65_536, 4_096, 57_344),
            (131_072, 4_096, 118_784),
        ] {
            let budget = ModelBudget::resolve(window, None, LOCAL_WINDOW, 4_096);
            assert_eq!((budget.output, budget.prompt), (output, prompt), "{window}");
            for used in [0, prompt / 2, prompt] {
                let reply = budget.reply_limit(used, 4_096);
                assert!((output..=4_096).contains(&reply));
                assert!(used + reply <= window, "{window} {used} {reply}");
            }
        }
    }

    #[test]
    fn plan_08_setting_lowers_a_reported_window_and_never_raises_it() {
        let window = |reported, setting| {
            let budget = ModelBudget::resolve(reported, setting, LOCAL_WINDOW, 1_024);
            (budget.window, budget.known)
        };
        assert_eq!(window(32_768, Some(16_384)), (16_384, true));
        assert_eq!(window(8_192, Some(65_536)), (8_192, true));
        assert_eq!(window(0, Some(65_536)), (65_536, true));
        assert_eq!(window(0, None), (LOCAL_WINDOW, false));
    }

    #[test]
    fn plan_08_ratio_only_grows() {
        let mut ratio = TokenRatio::UNKNOWN;
        assert_eq!(ratio.model_tokens(100), 100);
        ratio.observe(80, 100);
        assert_eq!(ratio.model_tokens(100), 80);
        ratio.observe(120, 100);
        ratio.observe(90, 100);
        assert_eq!(ratio.model_tokens(100), 120);
        assert_eq!(ratio.counted_tokens(120), 100);
    }

    #[test]
    fn plan_08_refusal_with_numbers_is_read() {
        let body = r#"{"error":{"code":400,"message":"m","type":"exceed_context_size_error","n_prompt_tokens":9000,"n_ctx":8192}}"#;
        let read = ContextExceeded::from_body(body).unwrap();
        assert_eq!((read.n_prompt_tokens, read.n_ctx), (9_000, 8_192));
        assert_eq!(
            ContextExceeded::from_body(r#"{"error":{"message":"m"}}"#),
            None
        );
    }
}
