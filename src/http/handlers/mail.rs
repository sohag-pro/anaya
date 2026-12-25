//! The Mail screen: gated mail with its actions, linked inboxes and sender rules, and Settings →
//! Mail for alerts, digest hours and quiet hours.

use std::collections::HashMap;

use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidRequest};
use serde_json::{Value, json};

use crate::mail::actions::{self, Action, Outcome};
use crate::mail::imap::{Imap, Login};
use crate::mail::{self, GMAIL_HOST, GMAIL_PORT, gate};
use crate::models::{
    Delivery, MailAccount, MailEncryption, MailMessage, MailProvider, MailRule, Person, RuleKind, Verdict,
};
use crate::settings;

const PAGE: u64 = 30;
const FILTERS: &[&str] = &["all", "now", "digest", "ignore", "pending"];

#[laravel::query]
pub struct IndexQuery {
    tab: Option<String>,
    v: Option<String>,
    open: Option<u64>,
    page: Option<u64>,
}

fn verdict_of(filter: &str) -> Option<Verdict> {
    match filter {
        "now" => Some(Verdict::Now),
        "digest" => Some(Verdict::Digest),
        "ignore" => Some(Verdict::Ignore),
        _ => None,
    }
}

struct Lookups {
    people: HashMap<u64, Person>,
    accounts: HashMap<u64, MailAccount>,
}

impl Lookups {
    async fn load(mails: &[MailMessage]) -> laravel::Result<Self> {
        let ids: Vec<u64> = mails.iter().filter_map(|mail| mail.person_id).collect();
        let people = if ids.is_empty() {
            HashMap::new()
        } else {
            Person::query()
                .filter(Person::id.is_in(ids))
                .get()
                .await?
                .into_iter()
                .map(|person| (person.id, person))
                .collect()
        };
        let accounts = MailAccount::query()
            .get()
            .await?
            .into_iter()
            .map(|account| (account.id, account))
            .collect();
        Ok(Self { people, accounts })
    }

    /// The inbox a mail came to, named only when more than one is linked.
    fn account(&self, mail: &MailMessage) -> Option<String> {
        if self.accounts.len() < 2 {
            return None;
        }
        self.accounts
            .get(&mail.mail_account_id)
            .map(|account| account.email.clone())
    }
}

fn mail_json(mail: &MailMessage, lookups: &Lookups) -> Value {
    let person = mail
        .person_id
        .and_then(|id| lookups.people.get(&id))
        .map(|person| json!({ "id": person.id, "name": person.display_name, "vip": person.vip }));
    json!({
        "id": mail.id,
        "subject": mail.subject,
        "fromName": mail.from_name,
        "fromEmail": mail.from_email,
        "person": person,
        "account": lookups.account(mail),
        "receivedAt": mail.received_at,
        "verdict": mail.verdict,
        "source": mail.verdict_source,
        "confidence": mail.confidence,
        "summary": mail.summary,
        "rule": mail.rule,
        "delivery": mail.delivery,
        "bulk": mail.bulk,
        "taskId": mail.task_id,
        "expenseId": mail.expense_id,
    })
}

fn detail_json(mail: &MailMessage, lookups: &Lookups) -> Value {
    let mut value = mail_json(mail, lookups);
    value["body"] = json!(mail.body_excerpt);
    value["actions"] = json!(mail.action_list());
    value
}

fn account_json(account: &MailAccount) -> Value {
    json!({
        "id": account.id,
        "email": account.email,
        "provider": account.provider,
        "host": account.imap_host,
        "port": account.imap_port,
        "encryption": account.imap_encryption,
        "validateCert": account.validate_cert,
        "enabled": account.enabled,
        "pollSeconds": account.poll_seconds,
        "lastCheckedAt": account.last_checked_at,
        "lastError": account.last_error,
    })
}

async fn count(verdict: Option<Verdict>, pending: bool) -> laravel::Result<u64> {
    let mut query = MailMessage::query();
    if let Some(verdict) = verdict {
        query = query.filter(MailMessage::verdict.eq(verdict));
    }
    if pending {
        query = query
            .filter(MailMessage::delivery.eq(Delivery::Pending))
            .filter(MailMessage::verdict.is_in([Verdict::Now, Verdict::Digest]));
    }
    query.count().await
}

/// `GET /mail`.
pub async fn index(Query(query): Query<IndexQuery>) -> laravel::Result<Page> {
    let tab = match query.tab.as_deref() {
        Some("accounts") => "accounts",
        Some("rules") => "rules",
        _ => "feed",
    };
    let filter = query
        .v
        .as_deref()
        .filter(|filter| FILTERS.contains(filter))
        .unwrap_or("all");
    let page = query.page.unwrap_or(1).clamp(1, 1000);
    let scoped = || {
        let mut found = MailMessage::query();
        if let Some(verdict) = verdict_of(filter) {
            found = found.filter(MailMessage::verdict.eq(verdict));
        }
        if filter == "pending" {
            found = found
                .filter(MailMessage::delivery.eq(Delivery::Pending))
                .filter(MailMessage::verdict.is_in([Verdict::Now, Verdict::Digest]));
        }
        found
    };
    let total = scoped().count().await?;
    let mut mails = scoped()
        .order_by(MailMessage::received_at.desc())
        .order_by(MailMessage::id.desc())
        .offset((page - 1) * PAGE)
        .limit(PAGE)
        .get()
        .await?;
    let opened = match query.open {
        Some(id) => MailMessage::find(id).await?,
        None => None,
    };
    if let Some(opened) = &opened {
        mails.push(opened.clone());
    }
    let lookups = Lookups::load(&mails).await?;
    if opened.is_some() {
        mails.pop();
    }
    let mut accounts: Vec<&MailAccount> = lookups.accounts.values().collect();
    accounts.sort_by_key(|account| account.id);
    let rules = MailRule::query()
        .order_by(MailRule::kind)
        .order_by(MailRule::pattern)
        .get()
        .await?;
    Ok(inertia::render(
        "Mail/Index",
        props! {
            tab => tab,
            filter => filter,
            counts => json!({
                "all": count(None, false).await?,
                "now": count(Some(Verdict::Now), false).await?,
                "digest": count(Some(Verdict::Digest), false).await?,
                "ignore": count(Some(Verdict::Ignore), false).await?,
                "pending": count(None, true).await?,
            }),
            mails => mails.iter().map(|mail| mail_json(mail, &lookups)).collect::<Vec<_>>(),
            pagination => json!({ "page": page, "perPage": PAGE, "total": total }),
            open => opened.as_ref().map(|mail| detail_json(mail, &lookups)),
            accounts => accounts.iter().map(|account| account_json(account)).collect::<Vec<_>>(),
            rules => rules.iter().map(|rule| json!({ "id": rule.id, "kind": rule.kind, "pattern": rule.pattern })).collect::<Vec<_>>(),
            alerts => settings::get_bool("mail.alerts").await?,
        },
    ))
}

async fn found(id: u64) -> laravel::Result<MailMessage> {
    match MailMessage::find(id).await? {
        Some(mail) => Ok(mail),
        None => laravel::abort!(404),
    }
}

/// `POST /mail/{id}/{action}`: task, read, archive or mute.
pub async fn act(imap: Inject<dyn Imap>, Params((id, action)): Params<(u64, String)>) -> laravel::Result<Redirect> {
    let Some(action) = Action::parse(&action) else {
        laravel::abort!(404)
    };
    let mut mail = found(id).await?;
    Ok(match actions::run(&*imap, &mut mail, action).await? {
        Outcome::Done(message) => Redirect::back().with("status", message),
        Outcome::Refused(message) => Redirect::back().with("error", message),
    })
}

#[laravel::input]
#[validate(authenticated)]
pub struct AccountForm {
    #[validate(required.message("Enter the inbox's address."), max_length(255))]
    email: String,
    #[validate(required.message("Enter the app password."), max_length(200))]
    password: String,
    provider: Option<String>,
    #[validate(max_length(255))]
    host: Option<String>,
    port: Option<i64>,
    encryption: Option<String>,
    validate_cert: Option<bool>,
}

fn host_ok(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host.contains('.')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
}

/// `POST /mail/accounts`: signs in first and saves the inbox only if that works.
pub async fn store_account(imap: Inject<dyn Imap>, form: ValidRequest<AccountForm>) -> laravel::Result<Redirect> {
    let mut errors = InvalidInput::new();
    let email = form.email.trim().to_lowercase();
    if gate::normalize_pattern(&email).is_none_or(|address| address.starts_with('@')) {
        errors.add("email", "Enter an email address, such as you@example.com.");
    } else if MailAccount::query()
        .filter(MailAccount::email.eq(email.as_str()))
        .count()
        .await?
        > 0
    {
        errors.add("email", "That inbox is already linked.");
    }
    let password: String = form.password.split_whitespace().collect();
    let provider = match form.provider.as_deref().unwrap_or("gmail") {
        "gmail" => MailProvider::Gmail,
        "imap" => MailProvider::Imap,
        _ => {
            errors.add("provider", "Choose Gmail or another IMAP server.");
            MailProvider::Gmail
        }
    };
    let (host, port, encryption, validate_cert) = match provider {
        MailProvider::Gmail => (GMAIL_HOST.to_owned(), GMAIL_PORT, MailEncryption::Ssl, true),
        MailProvider::Imap => {
            let host = form.host.as_deref().unwrap_or_default().trim().to_lowercase();
            if !host_ok(&host) {
                errors.add("host", "Enter the server's host name, such as mail.example.com.");
            }
            let port = form.port.unwrap_or(993);
            if !(1..=65_535).contains(&port) {
                errors.add("port", "Enter a port from 1 to 65535.");
            }
            let encryption = match form.encryption.as_deref().unwrap_or("ssl") {
                "ssl" => MailEncryption::Ssl,
                "starttls" => MailEncryption::Starttls,
                "none" => MailEncryption::None,
                _ => {
                    errors.add("encryption", "Choose how the connection is secured.");
                    MailEncryption::Ssl
                }
            };
            (host, port as i32, encryption, form.validate_cert.unwrap_or(true))
        }
    };
    if !errors.is_empty() {
        return Err(errors.into());
    }
    let login = Login {
        host: host.clone(),
        port: u16::try_from(port).unwrap_or(993),
        encryption,
        validate_cert,
        email: email.clone(),
        password: password.clone(),
    };
    if let Err(error) = imap.check(&login).await {
        errors.add("connection", format!("The handshake failed. {error}"));
        return Err(errors.into());
    }
    create!(MailAccount {
        email: email,
        provider: provider,
        imap_host: host,
        imap_port: port,
        imap_encryption: encryption,
        validate_cert: validate_cert,
        app_password: password.as_str(),
        enabled: true,
        poll_seconds: 30,
    })
    .await?;
    Ok(Redirect::back().with(
        "status",
        "Inbox linked. New mail from now on shows here; older mail is left alone.",
    ))
}

async fn account(id: u64) -> laravel::Result<MailAccount> {
    match MailAccount::find(id).await? {
        Some(account) => Ok(account),
        None => laravel::abort!(404),
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct EnabledForm {
    enabled: bool,
}

/// `POST /mail/accounts/{id}/enabled`.
pub async fn toggle_account(Params(id): Params<u64>, form: ValidRequest<EnabledForm>) -> laravel::Result<Redirect> {
    let mut found = account(id).await?;
    update!(found { enabled: form.enabled }).await?;
    let message = if form.enabled {
        "Checking this inbox again."
    } else {
        "Paused. Mail stays in the inbox."
    };
    Ok(Redirect::back().with("status", message))
}

/// `DELETE /mail/accounts/{id}`: the account and the mail read from it.
pub async fn destroy_account(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let found = account(id).await?;
    MailAccount::query()
        .filter(MailAccount::id.eq(found.id))
        .delete()
        .await?;
    Ok(Redirect::back().with("status", format!("Removed {}.", found.email)))
}

#[laravel::input]
#[validate(authenticated)]
pub struct RuleForm {
    #[validate(required.message("Choose mute or VIP."))]
    kind: String,
    #[validate(required.message("Enter an address or an @domain."), max_length(255))]
    pattern: String,
}

/// `POST /mail/rules`.
pub async fn store_rule(form: ValidRequest<RuleForm>) -> laravel::Result<Redirect> {
    let mut errors = InvalidInput::new();
    let kind = match form.kind.as_str() {
        "mute" => Some(RuleKind::Mute),
        "vip" => Some(RuleKind::Vip),
        _ => {
            errors.add("kind", "Choose mute or VIP.");
            None
        }
    };
    let pattern = gate::normalize_pattern(&form.pattern);
    if pattern.is_none() {
        errors.add(
            "pattern",
            "Enter an address, such as sam@example.com, or a domain, such as @example.com.",
        );
    }
    let (Some(kind), Some(pattern)) = (kind, pattern) else {
        return Err(errors.into());
    };
    let message = if mail::add_rule(kind, &pattern).await? {
        format!("Added {pattern}.")
    } else {
        format!("{pattern} already has that rule.")
    };
    Ok(Redirect::back().with("status", message))
}

/// `DELETE /mail/rules/{id}`.
pub async fn destroy_rule(Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let Some(rule) = MailRule::find(id).await? else {
        laravel::abort!(404)
    };
    MailRule::query().filter(MailRule::id.eq(rule.id)).delete().await?;
    Ok(Redirect::back().with("status", format!("Removed the rule for {}.", rule.pattern)))
}

/// Settings → Mail.
pub async fn settings() -> laravel::Result<Page> {
    Ok(inertia::render(
        "Settings/Mail",
        props! {
            values => settings::section("mail").await?,
            timezone => settings::get_str("general.timezone").await?,
        },
    ))
}
