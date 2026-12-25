use laravel::config::Section;

/// How Anaya calls language models. Every call tries the free OpenRouter chain in order; a purpose
/// that allows it then falls back to Claude when an Anthropic key is set.
#[derive(Debug, Clone, Section)]
pub struct Llm {
    #[env("OPENROUTER_API_KEY")]
    pub openrouter_key: Option<String>,
    /// Comma-separated OpenRouter model ids for text, tried in order. Free ids end in `:free`.
    #[env("LLM_MODELS", default = "openrouter/free")]
    pub models: String,
    /// The chain for calls that carry an image.
    #[env("LLM_VISION_MODELS", default = "openrouter/free")]
    pub vision_models: String,
    #[env("LLM_TIMEOUT", default = 40)]
    pub timeout_seconds: i64,
    #[env("ANTHROPIC_API_KEY")]
    pub anthropic_key: Option<String>,
    #[env("LLM_CLAUDE_MODEL", default = "claude-haiku-5-5")]
    pub claude_model: String,
}

fn list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Llm {
    pub fn chain(&self, vision: bool) -> Vec<String> {
        list(if vision { &self.vision_models } else { &self.models })
    }

    pub fn has_openrouter(&self) -> bool {
        self.openrouter_key.as_deref().is_some_and(|key| !key.trim().is_empty())
    }

    pub fn has_claude(&self) -> bool {
        self.anthropic_key.as_deref().is_some_and(|key| !key.trim().is_empty())
    }

    pub fn configured(&self) -> bool {
        self.has_openrouter() || self.has_claude()
    }
}

#[cfg(test)]
mod tests {
    use super::list;

    #[test]
    fn chains_drop_blanks() {
        assert_eq!(list(" a:free, ,b:free,"), vec!["a:free", "b:free"]);
    }
}
