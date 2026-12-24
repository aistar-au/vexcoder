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

/// Turns the local count of a prompt into tokens of the model and back.
///
/// The server expands instructions and tool definitions more than the history, so one factor
/// for the whole prompt counts a growing history too high. What the server has counted is
/// therefore taken as it is, and the factor is for the text after it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TokenRatio(Option<Reported>);

#[derive(Debug, Clone, Copy, PartialEq)]
struct Reported {
    /// The last prompt that the server counted, in tokens of the model and as counted here.
    model: f64,
    counted: f64,
    /// The highest number of model tokens for one counted token so far.
    ratio: f64,
}

impl TokenRatio {
    pub(crate) const UNKNOWN: Self = Self(None);

    pub(crate) fn observe(&mut self, reported: u64, counted: usize) {
        if reported > 0 && counted > 0 {
            let counted = counted as f64;
            let seen = (reported as f64 / counted).clamp(0.5, 3.0);
            self.0 = Some(Reported {
                model: seen * counted,
                counted,
                ratio: self.0.map_or(seen, |known| known.ratio.max(seen)),
            });
        }
    }

    pub(crate) fn model_tokens(self, counted: usize) -> usize {
        let Some(last) = self.0 else { return counted };
        let more = counted as f64 - last.counted;
        let tokens = if more >= 0.0 {
            last.model + more * last.ratio
        } else {
            last.model.min(counted as f64 * last.ratio)
        };
        tokens.ceil() as usize
    }

    /// The longest local count that has at most `model` tokens.
    pub(crate) fn counted_tokens(self, model: usize) -> usize {
        let Some(last) = self.0 else { return model };
        let more = model as f64 - last.model;
        let counted = if more >= 0.0 {
            last.counted + more / last.ratio
        } else {
            model as f64 / last.ratio
        };
        counted as usize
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
    fn plan_08_reported_prompt_is_not_estimated_again() {
        let mut ratio = TokenRatio::UNKNOWN;
        assert_eq!(ratio.model_tokens(2_200), 2_200);
        // Instructions and tools: half as much again. The history after them: a tenth more.
        ratio.observe(3_300, 2_200);
        assert_eq!(ratio.model_tokens(2_200), 3_300);
        for history in [500, 1_000, 2_000, 3_000] {
            let counted = 2_200 + history;
            let actual = 3_300 + history * 11 / 10;
            assert!(ratio.model_tokens(counted) >= actual, "new text: {history}");
            ratio.observe(actual as u64, counted);
            assert!(ratio.model_tokens(counted).abs_diff(actual) <= 1);
            // One factor for all of it said 1.5 times the count.
            assert!(ratio.model_tokens(counted) < counted * 3 / 2);
        }
    }

    #[test]
    fn plan_08_new_text_has_the_highest_ratio_seen() {
        let mut ratio = TokenRatio::UNKNOWN;
        ratio.observe(150, 100);
        ratio.observe(240, 200);
        assert_eq!(ratio.model_tokens(300), 240 + 150);
        // A shorter prompt may have lost the text that counted least.
        assert_eq!(ratio.model_tokens(120), 180);
        assert_eq!(ratio.model_tokens(190), 240);
    }

    #[test]
    fn plan_08_limit_and_estimate_fit_together() {
        let mut ratio = TokenRatio::UNKNOWN;
        for (reported, counted) in [(3_293, 2_190), (5_400, 4_100), (4_000, 2_700), (1, 900)] {
            ratio.observe(reported, counted);
            let mut before = 0;
            for model in (0..9_000).step_by(7) {
                let limit = ratio.counted_tokens(model);
                assert!(limit >= before);
                assert!(ratio.model_tokens(limit) <= model + 1);
                before = limit;
            }
        }
    }

    #[test]
    fn plan_08_impossible_report_is_limited() {
        for (reported, tokens) in [(1, 500), (50_000, 3_000)] {
            let mut ratio = TokenRatio::UNKNOWN;
            ratio.observe(reported, 1_000);
            assert_eq!(ratio.model_tokens(1_000), tokens);
        }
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
