use laravel::config::ai::{Ai, OpenAiCompatible};
use laravel::config::{self, Env};

/// Model providers. OpenRouter serves the free model chains every module uses first; Anthropic
/// (from `ANTHROPIC_API_KEY`) is the fallback for the few purposes that allow it, and Ollama (from
/// `OLLAMA_URL`) makes the embeddings behind Notes search.
#[config::section]
fn ai(env: &Env) -> Ai {
    let mut ai = Ai::from_env(env);
    let base = env
        .get::<String>("OPENROUTER_BASE_URL")
        .filter(|url| !url.trim().is_empty())
        .unwrap_or_else(|| "https://openrouter.ai/api/v1".to_owned());
    ai.add_provider(
        "openrouter",
        OpenAiCompatible::new(base)
            .api_key(env.get::<String>("OPENROUTER_API_KEY").unwrap_or_default())
            .header("X-Title", "Anaya")
            .default_model("openrouter/free"),
    );
    ai
}
