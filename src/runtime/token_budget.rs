//! Local request admission. Remote endpoints retain their existing output limits.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ModelBudget {
    pub window: usize,
    pub known: bool,
    pub output: usize,
    pub prompt: usize,
}

impl ModelBudget {
    pub(crate) fn local(reported: usize, setting: Option<usize>, requested: usize) -> Self {
        let window = if reported == 0 {
            setting.unwrap_or(4096)
        } else {
            reported.min(setting.unwrap_or(16384))
        };
        let output = requested.min(window / 4).max(256);
        Self {
            window,
            known: reported != 0 || setting.is_some(),
            output,
            prompt: window.saturating_sub(output + window / 16),
        }
    }

    pub(crate) fn reply_limit(self, prompt: usize, requested: usize) -> usize {
        requested.min(self.window.saturating_sub(prompt + self.window / 16))
    }
}

/// Turns the local count of a prompt into tokens of the model and back.
///
/// The server expands instructions and tool definitions more than the history, so one factor
/// for the whole prompt counts a growing history too high. What the server has counted is
/// therefore taken as it is, and the factor is for the text after it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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
    pub(crate) fn observe(&mut self, reported: u64, counted: usize) {
        if reported > 0 && counted > 0 {
            let counted = counted as f64;
            let seen = (reported as f64 / counted).clamp(1.0, 2.0);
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
