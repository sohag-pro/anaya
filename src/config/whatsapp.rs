use laravel::config::Section;

/// WhatsApp: the Meta WhatsApp Cloud API, talking to one owner number.
#[derive(Debug, Clone, Section)]
pub struct WhatsApp {
    /// The business phone number Anaya sends from, as the Graph API names it.
    #[env("WHATSAPP_PHONE_NUMBER_ID")]
    pub phone_number_id: Option<String>,
    /// A permanent system user token with the WhatsApp messaging permission.
    #[env("WHATSAPP_ACCESS_TOKEN")]
    pub access_token: Option<String>,
    /// The Meta app secret that signs every webhook body.
    #[env("WHATSAPP_APP_SECRET")]
    pub app_secret: Option<String>,
    /// The token Meta echoes back when it verifies the webhook address.
    #[env("WHATSAPP_VERIFY_TOKEN")]
    pub verify_token: Option<String>,
    /// The owner's number, digits only. Messages from any other number are dropped.
    #[env("WHATSAPP_OWNER_NUMBER")]
    pub owner_number: Option<String>,
    #[env("WHATSAPP_GRAPH_URL", default = "https://graph.facebook.com")]
    pub graph_url: String,
    #[env("WHATSAPP_GRAPH_VERSION", default = "v21.0")]
    pub graph_version: String,
    /// Seconds to wait for the Graph API.
    #[env("WHATSAPP_TIMEOUT", default = 15)]
    pub timeout: u64,
    /// The approved template sent outside the 24 hour window. It takes one body parameter.
    #[env("WHATSAPP_CRITICAL_TEMPLATE", default = "anaya_update")]
    pub critical_template: String,
    #[env("WHATSAPP_CRITICAL_TEMPLATE_LANG", default = "en")]
    pub critical_template_lang: String,
    /// Minutes before the window closes at which the owner gets a reminder, largest first.
    #[env("WHATSAPP_WINDOW_REMINDER_LEADS", default = "60,30")]
    pub window_reminder_leads: String,
    /// Days a message is kept before the daily purge deletes it.
    #[env("WHATSAPP_RETENTION_DAYS", default = 30)]
    pub retention_days: i64,
}

fn set(value: &Option<String>) -> bool {
    value.as_deref().is_some_and(|value| !value.trim().is_empty())
}

impl WhatsApp {
    /// Every secret and number is set.
    pub fn configured(&self) -> bool {
        self.missing().is_empty()
    }

    /// The environment names still blank, for the Settings page.
    pub fn missing(&self) -> Vec<&'static str> {
        [
            ("WHATSAPP_PHONE_NUMBER_ID", &self.phone_number_id),
            ("WHATSAPP_ACCESS_TOKEN", &self.access_token),
            ("WHATSAPP_APP_SECRET", &self.app_secret),
            ("WHATSAPP_VERIFY_TOKEN", &self.verify_token),
            ("WHATSAPP_OWNER_NUMBER", &self.owner_number),
        ]
        .into_iter()
        .filter(|(_, value)| !set(value))
        .map(|(name, _)| name)
        .collect()
    }

    /// The owner's number as digits, the way the Graph API writes `from` and `to`.
    pub fn owner(&self) -> Option<String> {
        let digits: String = self
            .owner_number
            .as_deref()?
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        (!digits.is_empty()).then_some(digits)
    }

    /// The reminder leads in minutes, largest first, each between 1 and 23 hours.
    pub fn reminder_leads(&self) -> Vec<i64> {
        let mut leads: Vec<i64> = self
            .window_reminder_leads
            .split(',')
            .filter_map(|lead| lead.trim().parse().ok())
            .filter(|lead| (1..=23 * 60).contains(lead))
            .collect();
        leads.sort_unstable_by(|a, b| b.cmp(a));
        leads.dedup();
        leads
    }
}
