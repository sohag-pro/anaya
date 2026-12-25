//! The Meta WhatsApp Cloud API behind a small trait. [`Graph`] talks to the real Graph API over
//! the framework's HTTP client; [`FakeWhatsApp`] records what would have gone out, for tests.
//! Both build request bodies with [`payload`], so the limits below hold for either.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use async_trait::async_trait;
use laravel::container::singleton;
use laravel::http::client;
use laravel::time::ToSpan;
use serde_json::{Value, json};

use crate::config::whatsapp::WhatsApp;
use crate::models::WaButton;

/// The longest text message.
pub const MAX_TEXT: usize = 4096;
/// The longest body of a button card.
pub const MAX_CARD_BODY: usize = 1024;
/// The most buttons on one card.
pub const MAX_BUTTONS: usize = 3;
/// The longest button title.
pub const MAX_BUTTON_TITLE: usize = 20;
/// The longest button id.
pub const MAX_BUTTON_ID: usize = 256;
/// The longest template parameter Anaya sends. Meta refuses newlines and long runs of spaces.
pub const MAX_TEMPLATE_PARAM: usize = 900;
/// The largest media file Anaya downloads.
pub const MAX_MEDIA_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Video,
    Document,
    Audio,
}

impl MediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MediaKind::Image => "image",
            MediaKind::Video => "video",
            MediaKind::Document => "document",
            MediaKind::Audio => "audio",
        }
    }
}

/// One message to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outbound {
    Text {
        body: String,
    },
    /// A card with up to three reply buttons.
    Buttons {
        body: String,
        buttons: Vec<WaButton>,
    },
    /// An approved template with one body parameter. The only kind allowed outside the window.
    Template {
        name: String,
        lang: String,
        param: String,
    },
    /// An image, video, document or audio file at a public link or an uploaded media id.
    Media {
        kind: MediaKind,
        source: String,
        caption: Option<String>,
        filename: Option<String>,
    },
}

impl Outbound {
    pub fn kind(&self) -> &'static str {
        match self {
            Outbound::Text { .. } => "text",
            Outbound::Buttons { .. } => "interactive",
            Outbound::Template { .. } => "template",
            Outbound::Media { kind, .. } => kind.as_str(),
        }
    }
}

/// A failure from the Graph API, in words the Settings page can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    /// The HTTP status, or 0 when nothing came back.
    pub status: u16,
    /// The Graph error code, such as 131047 for a closed window or 190 for an expired token.
    pub code: Option<i64>,
    pub message: String,
}

impl ApiError {
    pub fn new(status: u16, code: Option<i64>, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    /// Worth another try later: a timeout, rate limit or server error.
    pub fn retryable(&self) -> bool {
        self.status == 0 || self.status == 429 || self.status >= 500 || matches!(self.code, Some(4 | 80007 | 130429))
    }

    /// The token is expired or revoked.
    pub fn auth(&self) -> bool {
        self.status == 401 || matches!(self.code, Some(190))
    }

    /// Meta refused a free-form message because the 24 hour window is closed.
    pub fn window_closed(&self) -> bool {
        matches!(self.code, Some(131047))
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code {
            Some(code) => write!(f, "{} (code {code})", self.message),
            None => f.write_str(&self.message),
        }
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

/// A media file the owner sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub bytes: Vec<u8>,
    pub mime: Option<String>,
}

#[async_trait]
pub trait Cloud: Send + Sync {
    /// Sends one message and returns its wamid.
    async fn send(&self, to: &str, message: &Outbound, reply_to: Option<&str>) -> ApiResult<String>;
    /// Marks an inbound message read and shows the typing indicator.
    async fn mark_read(&self, wamid: &str) -> ApiResult<()>;
    /// Downloads a media file by its Graph API id.
    async fn download(&self, media_id: &str) -> ApiResult<Download>;

    async fn send_text(&self, to: &str, body: &str) -> ApiResult<String> {
        self.send(to, &Outbound::Text { body: body.to_owned() }, None).await
    }

    async fn send_buttons(&self, to: &str, body: &str, buttons: &[WaButton]) -> ApiResult<String> {
        let message = Outbound::Buttons {
            body: body.to_owned(),
            buttons: buttons.to_vec(),
        };
        self.send(to, &message, None).await
    }
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut kept: String = text.chars().take(max - 1).collect();
    kept.push('…');
    kept
}

/// Template parameters may not hold newlines, tabs or more than four spaces in a row.
pub fn template_param(text: &str) -> String {
    let flat = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    cut(&flat, MAX_TEMPLATE_PARAM)
}

/// The JSON body the Graph API takes for `message`, cut to its limits.
pub fn payload(to: &str, message: &Outbound, reply_to: Option<&str>) -> Value {
    let mut body = json!({
        "messaging_product": "whatsapp",
        "recipient_type": "individual",
        "to": to,
        "type": message.kind(),
    });
    match message {
        Outbound::Text { body: text } => {
            body["text"] = json!({ "body": cut(text, MAX_TEXT), "preview_url": false });
        }
        Outbound::Buttons { body: text, buttons } => {
            let buttons: Vec<Value> = buttons
                .iter()
                .take(MAX_BUTTONS)
                .map(|button| {
                    json!({
                        "type": "reply",
                        "reply": {
                            "id": button.id.chars().take(MAX_BUTTON_ID).collect::<String>(),
                            "title": cut(&button.title, MAX_BUTTON_TITLE),
                        },
                    })
                })
                .collect();
            body["interactive"] = json!({
                "type": "button",
                "body": { "text": cut(text, MAX_CARD_BODY) },
                "action": { "buttons": buttons },
            });
        }
        Outbound::Template { name, lang, param } => {
            body["template"] = json!({
                "name": name,
                "language": { "code": lang },
                "components": [{
                    "type": "body",
                    "parameters": [{ "type": "text", "text": template_param(param) }],
                }],
            });
        }
        Outbound::Media {
            kind,
            source,
            caption,
            filename,
        } => {
            let mut media = if source.contains("://") {
                json!({ "link": source })
            } else {
                json!({ "id": source })
            };
            if let Some(caption) = caption.as_deref().filter(|_| *kind != MediaKind::Audio) {
                media["caption"] = json!(cut(caption, MAX_CARD_BODY));
            }
            if let Some(filename) = filename.as_deref().filter(|_| *kind == MediaKind::Document) {
                media["filename"] = json!(filename);
            }
            body[kind.as_str()] = media;
        }
    }
    if let Some(wamid) = reply_to {
        body["context"] = json!({ "message_id": wamid });
    }
    body
}

/// Reads a Graph API error body.
pub fn error_of(status: u16, body: &Value) -> ApiError {
    let error = &body["error"];
    let message = error["message"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("The Graph API answered {status}."));
    ApiError::new(status, error["code"].as_i64(), cut(&message, 400))
}

#[singleton(as = dyn Cloud)]
async fn cloud() -> laravel::Result<Graph> {
    Ok(Graph::from_config(&crate::whatsapp::config()))
}

/// The real client.
pub struct Graph {
    base: String,
    phone_number_id: String,
    token: String,
    timeout: u64,
}

impl Graph {
    pub fn from_config(config: &WhatsApp) -> Self {
        Self {
            base: format!(
                "{}/{}",
                config.graph_url.trim_end_matches('/'),
                config.graph_version.trim_matches('/')
            ),
            phone_number_id: config.phone_number_id.clone().unwrap_or_default(),
            token: config.access_token.clone().unwrap_or_default(),
            timeout: config.timeout.max(1),
        }
    }

    fn ready(&self) -> ApiResult<()> {
        if self.phone_number_id.trim().is_empty() || self.token.trim().is_empty() {
            return Err(ApiError::new(
                0,
                None,
                "WhatsApp is not set up. Set the WHATSAPP_ variables on the server.",
            ));
        }
        Ok(())
    }

    async fn post(&self, body: Value) -> ApiResult<Value> {
        self.ready()?;
        let url = format!("{}/{}/messages", self.base, self.phone_number_id);
        let response = client::post(&url)
            .token(&self.token)
            .timeout((self.timeout as i64).seconds())
            .json(body)
            .await
            .map_err(|error| ApiError::new(0, None, format!("The Graph API could not be reached: {error}")))?;
        let status = response.status().as_u16();
        let body: Value = response.json().unwrap_or(Value::Null);
        if !(200..300).contains(&status) {
            return Err(error_of(status, &body));
        }
        Ok(body)
    }

    async fn get(&self, url: &str) -> ApiResult<client::Response> {
        let response = client::get(url)
            .token(&self.token)
            .timeout((self.timeout as i64 * 4).seconds())
            .await
            .map_err(|error| ApiError::new(0, None, format!("The Graph API could not be reached: {error}")))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(error_of(status, &response.json().unwrap_or(Value::Null)));
        }
        Ok(response)
    }
}

#[async_trait]
impl Cloud for Graph {
    async fn send(&self, to: &str, message: &Outbound, reply_to: Option<&str>) -> ApiResult<String> {
        let answer = self.post(payload(to, message, reply_to)).await?;
        answer["messages"][0]["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| ApiError::new(200, None, "The Graph API sent no message id."))
    }

    async fn mark_read(&self, wamid: &str) -> ApiResult<()> {
        self.post(json!({
            "messaging_product": "whatsapp",
            "status": "read",
            "message_id": wamid,
            "typing_indicator": { "type": "text" },
        }))
        .await
        .map(|_| ())
    }

    async fn download(&self, media_id: &str) -> ApiResult<Download> {
        self.ready()?;
        let info: Value = self
            .get(&format!("{}/{media_id}", self.base))
            .await?
            .json()
            .unwrap_or(Value::Null);
        if info["file_size"].as_u64().is_some_and(|size| size > MAX_MEDIA_BYTES) {
            return Err(ApiError::new(413, None, "The file is larger than 40 MB."));
        }
        let Some(url) = info["url"].as_str() else {
            return Err(ApiError::new(200, None, "The Graph API sent no media address."));
        };
        let response = self.get(url).await?;
        let bytes = response.bytes().to_vec();
        if bytes.len() as u64 > MAX_MEDIA_BYTES {
            return Err(ApiError::new(413, None, "The file is larger than 40 MB."));
        }
        Ok(Download {
            bytes,
            mime: info["mime_type"].as_str().map(str::to_owned),
        })
    }
}

/// One message the fake would have sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentMessage {
    pub to: String,
    pub message: Outbound,
    pub reply_to: Option<String>,
    pub wamid: String,
}

impl SentMessage {
    /// The text the owner would read: the body, the template parameter or the caption.
    pub fn text(&self) -> String {
        match &self.message {
            Outbound::Text { body } | Outbound::Buttons { body, .. } => body.clone(),
            Outbound::Template { param, .. } => param.clone(),
            Outbound::Media { caption, .. } => caption.clone().unwrap_or_default(),
        }
    }
}

/// An in-memory Graph API for tests.
#[derive(Default)]
pub struct FakeWhatsApp {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    sent: Vec<SentMessage>,
    read: Vec<String>,
    media: HashMap<String, Download>,
    failure: Option<ApiError>,
    /// Refuse free-form messages as if the window were closed.
    window_closed: bool,
}

impl FakeWhatsApp {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sent(&self) -> Vec<SentMessage> {
        self.state.lock().expect("fake lock").sent.clone()
    }

    pub fn read(&self) -> Vec<String> {
        self.state.lock().expect("fake lock").read.clone()
    }

    /// Makes a media id downloadable.
    pub fn upload(&self, media_id: &str, bytes: impl Into<Vec<u8>>, mime: &str) {
        self.state.lock().expect("fake lock").media.insert(
            media_id.to_owned(),
            Download {
                bytes: bytes.into(),
                mime: Some(mime.to_owned()),
            },
        );
    }

    /// Makes every call fail with this error, or succeed again with None.
    pub fn fail(&self, error: Option<ApiError>) {
        self.state.lock().expect("fake lock").failure = error;
    }

    /// Makes Meta refuse free-form messages with the closed window error.
    pub fn close_window(&self, closed: bool) {
        self.state.lock().expect("fake lock").window_closed = closed;
    }
}

#[async_trait]
impl Cloud for FakeWhatsApp {
    async fn send(&self, to: &str, message: &Outbound, reply_to: Option<&str>) -> ApiResult<String> {
        let mut state = self.state.lock().expect("fake lock");
        if let Some(failure) = &state.failure {
            return Err(failure.clone());
        }
        if state.window_closed && !matches!(message, Outbound::Template { .. }) {
            return Err(ApiError::new(
                400,
                Some(131047),
                "Re-engagement message: more than 24 hours have passed.",
            ));
        }
        let wamid = format!("wamid.fake.{}", state.sent.len() + 1);
        state.sent.push(SentMessage {
            to: to.to_owned(),
            message: message.clone(),
            reply_to: reply_to.map(str::to_owned),
            wamid: wamid.clone(),
        });
        Ok(wamid)
    }

    async fn mark_read(&self, wamid: &str) -> ApiResult<()> {
        let mut state = self.state.lock().expect("fake lock");
        if let Some(failure) = &state.failure {
            return Err(failure.clone());
        }
        state.read.push(wamid.to_owned());
        Ok(())
    }

    async fn download(&self, media_id: &str) -> ApiResult<Download> {
        let state = self.state.lock().expect("fake lock");
        if let Some(failure) = &state.failure {
            return Err(failure.clone());
        }
        state
            .media
            .get(media_id)
            .cloned()
            .ok_or_else(|| ApiError::new(404, Some(100), "Unknown media id."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(id: &str, title: &str) -> WaButton {
        WaButton {
            id: id.into(),
            title: title.into(),
        }
    }

    #[test]
    fn a_text_is_cut_to_the_limit() {
        let body = payload("15550100123", &Outbound::Text { body: "a".repeat(5000) }, None);
        assert_eq!(body["type"], "text");
        assert_eq!(body["to"], "15550100123");
        assert_eq!(body["text"]["body"].as_str().unwrap().chars().count(), MAX_TEXT);
        assert!(body.get("context").is_none());
    }

    #[test]
    fn a_card_keeps_three_buttons_with_short_titles() {
        let message = Outbound::Buttons {
            body: "Pay the rent".into(),
            buttons: vec![
                button("task:1:done", "Done"),
                button("task:1:snooze", "Remind me in an hour please"),
                button("c", "C"),
                button("d", "D"),
            ],
        };
        let body = payload("15550100123", &message, Some("wamid.A"));
        let buttons = body["interactive"]["action"]["buttons"].as_array().unwrap();
        assert_eq!(buttons.len(), 3);
        assert_eq!(buttons[0]["reply"]["id"], "task:1:done");
        assert_eq!(
            buttons[1]["reply"]["title"].as_str().unwrap().chars().count(),
            MAX_BUTTON_TITLE
        );
        assert_eq!(body["interactive"]["type"], "button");
        assert_eq!(body["context"]["message_id"], "wamid.A");
    }

    #[test]
    fn a_template_parameter_is_one_line() {
        assert_eq!(
            template_param("Server down\n\n  Disk   full\t now"),
            "Server down · Disk full now"
        );
        let message = Outbound::Template {
            name: "anaya_update".into(),
            lang: "en".into(),
            param: "One\nTwo".into(),
        };
        let body = payload("1", &message, None);
        assert_eq!(body["template"]["name"], "anaya_update");
        assert_eq!(body["template"]["language"]["code"], "en");
        assert_eq!(body["template"]["components"][0]["parameters"][0]["text"], "One · Two");
    }

    #[test]
    fn media_goes_by_link_or_id() {
        let by_link = Outbound::Media {
            kind: MediaKind::Document,
            source: "https://files.example.test/report.pdf".into(),
            caption: Some("Report".into()),
            filename: Some("report.pdf".into()),
        };
        let body = payload("1", &by_link, None);
        assert_eq!(body["type"], "document");
        assert_eq!(body["document"]["link"], "https://files.example.test/report.pdf");
        assert_eq!(body["document"]["filename"], "report.pdf");
        let by_id = Outbound::Media {
            kind: MediaKind::Audio,
            source: "998877".into(),
            caption: Some("ignored".into()),
            filename: None,
        };
        let body = payload("1", &by_id, None);
        assert_eq!(body["audio"], json!({ "id": "998877" }));
    }

    #[test]
    fn errors_say_whether_to_retry() {
        let closed = error_of(
            400,
            &json!({ "error": { "message": "Re-engagement message", "code": 131047 } }),
        );
        assert!(closed.window_closed());
        assert!(!closed.retryable());
        assert!(error_of(401, &json!({ "error": { "code": 190, "message": "expired" } })).auth());
        assert!(error_of(503, &Value::Null).retryable());
        assert_eq!(error_of(500, &Value::Null).message, "The Graph API answered 500.");
    }
}
