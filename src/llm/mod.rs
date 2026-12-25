//! One gateway for every non-agentic model call: a chain of free OpenRouter models per call, JSON
//! answers parsed leniently, Claude as the fallback for purposes that allow it, and one usage row
//! per attempt. Text leaves the app only after the caller's PII shield masks it.

use std::time::Instant;

use laravel::ai::{self, Attachment, ProviderError, ReasoningEffort};
use laravel::cache;
use laravel::db;
use laravel::time::ToSpan;
use serde::de::DeserializeOwned;

use crate::config::llm::Llm;
use crate::pii::{self, PiiShield};

/// Why a call is made. Each purpose carries its own rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Notes: title, summary, tags and search terms for a captured note.
    NoteCatalog,
    /// Notes: the text and a description of a captured image.
    NoteVision,
    /// Notes: clean markdown from a fetched web page.
    NoteLink,
    /// Notes: a rewrite of a note's text on request.
    NoteRewrite,
    /// Notes: a catalog for a group of notes.
    PacketCatalog,
    /// Notes: the text of a PDF. Only Claude reads documents.
    NoteDocument,
    /// Tasks: tasks, due dates and priorities found in free text.
    TaskExtract,
    /// Mail: whether a mail needs the owner now, can wait for the digest, or can be ignored.
    MailGate,
    /// Mail: a two-line summary of a mail.
    MailSummary,
    /// Mail: the spend in a bank or card alert mail that no SMS template read.
    MailExpense,
    /// Assistant: an answer from the owner's notes, tasks, people and spending.
    AssistantAnswer,
    /// Assistant: where a statement goes, with its title, due time or amount.
    AssistantCapture,
    /// Assistant: today's open tasks laid out as time blocks.
    AssistantPlan,
    /// Assistant: a few sentences on top of a brief's facts.
    AssistantBrief,
    /// Assistant: a title and summary for an archived conversation.
    AssistantTitle,
}

impl Purpose {
    pub fn key(self) -> &'static str {
        match self {
            Self::NoteCatalog => "note_catalog",
            Self::NoteVision => "note_vision",
            Self::NoteLink => "note_link",
            Self::NoteRewrite => "note_rewrite",
            Self::PacketCatalog => "packet_catalog",
            Self::NoteDocument => "note_document",
            Self::TaskExtract => "task_extract",
            Self::MailGate => "mail_gate",
            Self::MailSummary => "mail_summary",
            Self::MailExpense => "mail_expense",
            Self::AssistantAnswer => "assistant_answer",
            Self::AssistantCapture => "assistant_capture",
            Self::AssistantPlan => "assistant_plan",
            Self::AssistantBrief => "assistant_brief",
            Self::AssistantTitle => "assistant_title",
        }
    }

    /// Whether Claude may answer when every free model fails. Mail purposes stay on free models.
    pub fn claude_fallback(self) -> bool {
        matches!(
            self,
            Self::NoteCatalog
                | Self::NoteVision
                | Self::NoteLink
                | Self::PacketCatalog
                | Self::NoteDocument
                | Self::TaskExtract
                | Self::AssistantAnswer
                | Self::AssistantCapture
                | Self::AssistantPlan
                | Self::AssistantBrief
                | Self::AssistantTitle
        )
    }

    /// Whether the free chain may take the call.
    fn free(self) -> bool {
        !matches!(self, Self::NoteDocument)
    }

    fn reasoning(self) -> ReasoningEffort {
        ReasoningEffort::Low
    }
}

/// A model call that could not be answered. The message is safe to show and to store.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct LlmError(pub String);

pub type LlmResult<T> = Result<T, LlmError>;

/// A model's answer and who gave it.
#[derive(Debug, Clone)]
pub struct Answer {
    pub text: String,
    pub provider: String,
    pub model: String,
}

impl Answer {
    /// The answer as JSON of type `T`, tolerating code fences and prose around the object.
    pub fn json<T: DeserializeOwned>(&self) -> LlmResult<T> {
        parse_json(&self.text).ok_or_else(|| LlmError("The model's answer wasn't the JSON asked for.".into()))
    }
}

/// One call, built up before `send`.
pub struct Ask {
    purpose: Purpose,
    system: String,
    user: String,
    images: Vec<(Vec<u8>, String)>,
    json: bool,
    shield: Option<PiiShield>,
}

pub fn ask(purpose: Purpose) -> Ask {
    Ask {
        purpose,
        system: String::new(),
        user: String::new(),
        images: Vec::new(),
        json: false,
        shield: None,
    }
}

const BENCH_DAYS: i64 = 7;
const JSON_RULE: &str = "Answer with one JSON object only: no prose before or after it and no code fences.";

fn bench_key(model: &str) -> String {
    format!("llm.bench.{model}")
}

fn config() -> Llm {
    laravel::config().section::<Llm>().clone()
}

impl Ask {
    pub fn system(mut self, text: impl Into<String>) -> Self {
        self.system = text.into();
        self
    }

    pub fn user(mut self, text: impl Into<String>) -> Self {
        self.user = text.into();
        self
    }

    /// Adds an image. Only PNG, JPEG, GIF and WebP are sent.
    pub fn image(mut self, bytes: Vec<u8>, mime: &str) -> Self {
        if matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/webp") {
            self.images.push((bytes, mime.to_owned()));
        }
        self
    }

    /// Adds a PDF, for purposes that send documents.
    pub fn document(mut self, bytes: Vec<u8>) -> Self {
        self.images.push((bytes, "application/pdf".to_owned()));
        self
    }

    /// Masks with this shield instead of a fresh one, so a conversation keeps its tokens.
    pub fn shield(mut self, shield: PiiShield) -> Self {
        self.shield = Some(shield);
        self
    }

    pub fn json(mut self) -> Self {
        self.json = true;
        self
    }

    fn instructions(&self) -> String {
        if self.json {
            format!("{}\n\n{JSON_RULE}", self.system.trim())
        } else {
            self.system.trim().to_owned()
        }
    }

    async fn attempt(&self, config: &Llm, provider: &str, model: &str) -> laravel::Result<Answer> {
        let mut pending = ai::agent(self.instructions())
            .prompt(self.user.clone())
            .provider(provider)
            .model(model)
            .timeout(config.timeout_seconds.max(1).seconds());
        if provider == "openrouter" {
            pending = pending.reasoning(self.purpose.reasoning());
        }
        for (bytes, mime) in &self.images {
            pending = pending.attach(Attachment::from_bytes(bytes.clone(), mime.as_str()));
        }
        let started = Instant::now();
        let result = pending.await;
        let elapsed = started.elapsed().as_millis().min(i32::MAX as u128) as i32;
        let (input, output, error) = match &result {
            Ok(response) => (response.usage.input_tokens, response.usage.output_tokens, None),
            Err(error) => (0, 0, Some(error.to_string())),
        };
        log(
            self.purpose,
            provider,
            model,
            input as i64,
            output as i64,
            elapsed,
            error.as_deref(),
        )
        .await;
        let response = result?;
        Ok(Answer {
            text: response.output,
            provider: provider.to_owned(),
            model: model.to_owned(),
        })
    }

    /// Sends the call down the chain. The first model whose answer is usable wins.
    /// Masks personal data in the user text, sends the call down the chain, and restores the
    /// answer. A masking fault sends nothing. The system prompt is the app's own and is not masked.
    pub async fn send(mut self) -> LlmResult<Answer> {
        let mut shield = match self.shield.take() {
            Some(shield) => shield,
            None => PiiShield::new().with_known(pii::known_values().await.map_err(|_| unmasked())?),
        };
        self.user = shield.mask(&self.user).map_err(|_| unmasked())?;
        let mut answer = self.send_masked().await?;
        answer.text = shield.restore_stored(&answer.text);
        Ok(answer)
    }

    async fn send_masked(&self) -> LlmResult<Answer> {
        let config = config();
        if !config.configured() {
            return Err(LlmError(
                "No model provider is set up. Add an OpenRouter or Anthropic key.".into(),
            ));
        }
        if !self.purpose.free() && !config.has_claude() {
            return Err(LlmError("Reading this needs an Anthropic key.".into()));
        }
        let mut last = None;
        if config.has_openrouter() && self.purpose.free() {
            for model in config.chain(!self.images.is_empty()) {
                if cache::has(&bench_key(&model)).await.unwrap_or(false) {
                    continue;
                }
                match self.attempt(&config, "openrouter", &model).await {
                    Ok(answer) if self.usable(&answer) => return Ok(answer),
                    Ok(_) => last = Some("The model's answer wasn't usable.".to_owned()),
                    Err(error) => {
                        let status = error
                            .downcast_ref::<ProviderError>()
                            .and_then(|provider| provider.status);
                        if matches!(status, Some(403 | 404)) {
                            let _ = cache::put(&bench_key(&model), true, (BENCH_DAYS * 24).hours()).await;
                        }
                        last = Some(error.to_string());
                    }
                }
            }
        }
        if self.purpose.claude_fallback() && config.has_claude() {
            match self.attempt(&config, "anthropic", &config.claude_model).await {
                Ok(answer) if self.usable(&answer) => return Ok(answer),
                Ok(_) => last = Some("The model's answer wasn't usable.".to_owned()),
                Err(error) => last = Some(error.to_string()),
            }
        }
        tracing::warn!(
            purpose = self.purpose.key(),
            error = last.as_deref().unwrap_or(""),
            "every model failed"
        );
        Err(LlmError("No model could answer right now. Try again shortly.".into()))
    }

    fn usable(&self, answer: &Answer) -> bool {
        !answer.text.trim().is_empty() && (!self.json || parse_json::<serde_json::Value>(&answer.text).is_some())
    }
}

fn unmasked() -> LlmError {
    LlmError("Personal details couldn't be hidden, so nothing was sent to the model.".into())
}

/// Usage logging never fails a call.
async fn log(purpose: Purpose, provider: &str, model: &str, input: i64, output: i64, ms: i32, error: Option<&str>) {
    let key = purpose.key();
    let success = error.is_none();
    let error = error.map(|text| text.chars().take(500).collect::<String>());
    let now = laravel::now();
    let result = db::query!(
        "INSERT INTO llm_usage_events (purpose, provider, model, input_tokens, output_tokens, duration_ms, success, error, created_at)
         VALUES ({key}, {provider}, {model}, {input}, {output}, {ms}, {success}, {error}, {now})"
    )
    .insert()
    .await;
    if let Err(error) = result {
        tracing::warn!(%error, "couldn't log model usage");
    }
}

/// Parses JSON out of a model's answer: bare, inside a code fence, or with prose around it.
pub fn parse_json<T: DeserializeOwned>(text: &str) -> Option<T> {
    let text = text.trim();
    if let Ok(value) = serde_json::from_str(text) {
        return Some(value);
    }
    let unfenced = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|rest| rest.trim_end().strip_suffix("```"))
        .map(str::trim);
    if let Some(inner) = unfenced
        && let Ok(value) = serde_json::from_str(inner)
    {
        return Some(value);
    }
    let start = text.find(['{', '['])?;
    let end = text.rfind(['}', ']'])?;
    (end > start)
        .then(|| serde_json::from_str(&text[start..=end]).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::parse_json;

    #[test]
    fn json_comes_out_of_fences_and_prose() {
        let want = json!({ "title": "A" });
        assert_eq!(parse_json::<Value>(r#"{"title":"A"}"#), Some(want.clone()));
        assert_eq!(
            parse_json::<Value>("```json\n{\"title\":\"A\"}\n```"),
            Some(want.clone())
        );
        assert_eq!(parse_json::<Value>("Here it is:\n{\"title\":\"A\"}\nDone."), Some(want));
        assert_eq!(parse_json::<Value>("no json here"), None);
    }
}
