mod support;

use std::sync::Arc;

use app::mail::imap::{FakeImap, Imap};
use app::mail::{self, digest, process};
use app::models::{
    Delivery, Expense, MailAccount, MailEncryption, MailMessage, MailProvider, MailRule, Person, PersonChannel,
    PushSubscription, RuleKind, Task, TaskSource, TaskStatus, Verdict, VerdictSource,
};
use app::push;
use base64ct::{Base64UrlUnpadded, Encoding as _};
use laravel::http::client::{self, Request};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use support::*;
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::Generate as _;
use web_push_native::p256::elliptic_curve::sec1::ToSec1Point as _;

const CHAT: &str = "openrouter.example.test/api/v1/chat/completions*";
const PUSH: &str = "push.example.test/*";

fn app_with_key() -> Application {
    app::testing::configure()
        .with_env("OPENROUTER_API_KEY", "test-key")
        .create()
}

fn app_with_push() -> Application {
    let (public, private) = push::generate_keys();
    app::testing::configure()
        .with_env("WEBPUSH_VAPID_PUBLIC_KEY", public)
        .with_env("WEBPUSH_VAPID_PRIVATE_KEY", private)
        .with_env("WEBPUSH_VAPID_SUBJECT", "mailto:owner@example.com")
        .create()
}

fn reply(text: &str) -> Value {
    json!({
        "id": "r1", "object": "chat.completion", "model": "x",
        "choices": [{ "index": 0, "finish_reason": "stop", "message": { "role": "assistant", "content": text } }],
        "usage": { "prompt_tokens": 12, "completion_tokens": 5, "total_tokens": 17 }
    })
}

fn sent_text(request: &Request) -> String {
    String::from_utf8_lossy(request.body()).into_owned()
}

/// Quiet hours off, so alerts don't depend on when the tests run.
async fn never_quiet() -> laravel::Result<()> {
    app::settings::put("mail.quiet_from", &json!(0), None).await?;
    app::settings::put("mail.quiet_to", &json!(0), None).await
}

async fn subscribed(user_id: u64) -> laravel::Result<PushSubscription> {
    let public = SecretKey::generate().public_key().to_sec1_point(false);
    create!(PushSubscription {
        user_id: user_id,
        endpoint: "https://push.example.test/send/abc".to_owned(),
        p256dh: Base64UrlUnpadded::encode_string(public.as_bytes()),
        auth: Base64UrlUnpadded::encode_string(&[7u8; 16]),
        label: "Firefox on Linux".to_owned(),
    })
    .await
}

async fn inbox() -> laravel::Result<MailAccount> {
    create!(MailAccount {
        email: "operator@example.com",
        provider: MailProvider::Imap,
        imap_host: "imap.example.com",
        imap_port: 993,
        imap_encryption: MailEncryption::Ssl,
        validate_cert: true,
        app_password: "app-password",
        enabled: true,
        poll_seconds: 30,
    })
    .await
}

fn raw(uid: u32, from: &str, subject: &str, body: &str) -> String {
    format!(
        "From: {from}\r\nSubject: {subject}\r\nMessage-ID: <m{uid}@mail.example>\r\nDate: Tue, 03 Nov 2026 10:00:00 +0000\r\n\r\n{body}\r\n"
    )
}

async fn stored(
    account: &MailAccount,
    from: &str,
    subject: &str,
    body: &str,
    bulk: bool,
) -> laravel::Result<MailMessage> {
    let count = MailMessage::query().count().await?;
    create!(MailMessage {
        mail_account_id: account.id,
        uid: count as i64 + 1,
        message_id: format!("stored-{count}@mail.example"),
        from_email: Some(from.to_owned()),
        from_name: None::<String>,
        subject: Some(subject.to_owned()),
        received_at: Timestamp::now(),
        body_excerpt: Some(body.to_owned()),
        bulk: bulk,
        delivery: Delivery::Pending,
    })
    .await
}

async fn reload(mail: &MailMessage) -> laravel::Result<MailMessage> {
    Ok(MailMessage::find(mail.id).await?.expect("still there"))
}

#[laravel::test]
async fn polling_starts_at_the_top_and_reads_only_new_mail(app: Application) -> laravel::Result<()> {
    let fake = Arc::new(FakeImap::new(7));
    app.swap_as(Arc::clone(&fake) as Arc<dyn Imap>);
    for uid in 1..=3 {
        fake.deliver(uid, raw(uid, "old@example.com", "Old news", "Before linking"));
    }
    let mut account = inbox().await?;

    assert_eq!(mail::poll().await?, 0, "no backfill on the first poll");
    let account_now = MailAccount::find(account.id).await?.unwrap();
    assert_eq!((account_now.uid_validity, account_now.last_uid), (Some(7), Some(3)));
    assert_eq!(fake.logins(), vec!["operator@example.com"]);

    fake.deliver(4, raw(4, "Sam <sam@example.com>", "Lunch on Friday", "Are you free?"));
    fake.deliver(5, raw(5, "sam@example.com", "Agenda", "Here it is."));
    account = account_now;
    assert_eq!(mail::poll_account(&*fake, &mut account).await?, 2);
    assert_eq!(account.last_uid, Some(5));
    assert!(account.last_error.is_none());
    let first = MailMessage::query().order_by(MailMessage::uid).first().await?.unwrap();
    assert_eq!(first.uid, 4);
    assert_eq!(first.from_email.as_deref(), Some("sam@example.com"));
    assert_eq!(first.from_name.as_deref(), Some("Sam"));
    assert_eq!(first.verdict, Some(Verdict::Digest), "processed straight away");

    // The same mail seen again, under new UIDs after a reset, is not read twice.
    fake.reset_uids(9);
    assert_eq!(mail::poll_account(&*fake, &mut account).await?, 0);
    assert_eq!((account.uid_validity, account.last_uid), (Some(9), Some(5)));
    assert_eq!(MailMessage::query().count().await?, 2);

    // Not due again until its interval passes.
    assert_eq!(mail::poll().await?, 0);
    assert_eq!(fake.logins().len(), 3);
    Ok(())
}

#[laravel::test]
async fn a_failed_poll_is_saved_on_the_account(_app: Application) -> laravel::Result<()> {
    let fake = FakeImap::new(1);
    fake.fail(Some("Sign-in refused: invalid credentials"));
    let mut account = inbox().await?;
    assert_eq!(mail::poll_account(&fake, &mut account).await?, 0);
    assert_eq!(
        account.last_error.as_deref(),
        Some("Sign-in refused: invalid credentials")
    );
    assert!(account.last_checked_at.is_some());
    assert_eq!(account.last_uid, None);
    Ok(())
}

#[laravel::test]
async fn rules_and_keywords_gate_mail_without_a_model(_app: Application) -> laravel::Result<()> {
    let account = inbox().await?;
    mail::add_rule(RuleKind::Mute, "@promo.example").await?;
    let person = create!(Person {
        display_name: "Rafi Ahmed",
        vip: true,
        search_blob: "rafi ahmed",
    })
    .await?;
    create!(PersonChannel {
        person_id: person.id,
        kind: "email",
        value: "Rafi@Northwind.example",
        is_primary: true,
        position: 0,
    })
    .await?;

    let muted = stored(&account, "deals@promo.example", "Payment reminder", "Urgent!", false).await?;
    let bulk = stored(&account, "news@list.example", "Weekly roundup", "Ten stories", true).await?;
    let urgent = stored(&account, "ops@example.com", "Action required", "Renew today", false).await?;
    let plain = stored(&account, "friend@example.com", "Photos", "From the weekend", false).await?;
    let vip = stored(
        &account,
        "rafi@northwind.example",
        "Newsletter",
        "Our monthly notes",
        true,
    )
    .await?;
    for mail in [&muted, &bulk, &urgent, &plain, &vip] {
        process::process(mail.id).await?;
    }

    let muted = reload(&muted).await?;
    assert_eq!(muted.verdict, Some(Verdict::Ignore));
    assert_eq!(muted.verdict_source, Some(VerdictSource::Rule));
    assert_eq!(muted.rule.as_deref(), Some("Muted sender"));
    assert_eq!(muted.delivery, Delivery::Skipped);
    assert_eq!(reload(&bulk).await?.rule.as_deref(), Some("Bulk mail"));

    let urgent = reload(&urgent).await?;
    assert_eq!(urgent.verdict, Some(Verdict::Now));
    assert_eq!(urgent.verdict_source, Some(VerdictSource::Fallback));
    assert_eq!(
        urgent.summary.as_deref(),
        Some("Renew today"),
        "the first lines stand in for a summary"
    );
    assert_eq!(
        urgent.delivery,
        Delivery::Pending,
        "no browser took the alert, so it waits"
    );

    assert_eq!(reload(&plain).await?.verdict, Some(Verdict::Digest));
    let vip = reload(&vip).await?;
    assert_eq!(vip.verdict, Some(Verdict::Digest), "a VIP's bulk mail is not ignored");
    assert_eq!(vip.person_id, Some(person.id));
    Ok(())
}

#[laravel::test(app = app_with_key)]
async fn a_confident_model_choice_wins_and_a_doubtful_one_falls_back(_app: Application) -> laravel::Result<()> {
    let account = inbox().await?;
    let sure = stored(
        &account,
        "sales@leads.example",
        "Quick question",
        "Do you have 15 minutes?",
        false,
    )
    .await?;
    {
        let _http = client::fake().with(CHAT, |request: &Request| {
            let text = sent_text(request);
            if text.contains("Choose exactly one option") {
                client::response().json(reply(r#"{"choice": "ignore", "confidence": 0.92}"#))
            } else {
                client::response().json(reply("A sales pitch."))
            }
        });
        process::process(sure.id).await?;
    }
    let sure = reload(&sure).await?;
    assert_eq!(sure.verdict, Some(Verdict::Ignore));
    assert_eq!(sure.verdict_source, Some(VerdictSource::Model));
    assert_eq!(sure.confidence, Some(0.92));
    assert_eq!(sure.delivery, Delivery::Skipped);

    let doubt = stored(
        &account,
        "billing@vendor.example",
        "Invoice 2041",
        "Your invoice is attached.",
        false,
    )
    .await?;
    let http = client::fake().with(CHAT, |request: &Request| {
        let text = sent_text(request);
        if text.contains("Choose exactly one option") {
            client::response().json(reply(r#"{"choice": "ignore", "confidence": 0.3}"#))
        } else {
            client::response().json(reply("Invoice 2041 from the vendor.\nNothing due yet."))
        }
    });
    process::process(doubt.id).await?;
    let doubt = reload(&doubt).await?;
    assert_eq!(doubt.verdict, Some(Verdict::Now), "\"invoice\" is an urgent word");
    assert_eq!(doubt.verdict_source, Some(VerdictSource::Fallback));
    assert_eq!(
        doubt.summary.as_deref(),
        Some("Invoice 2041 from the vendor.\nNothing due yet.")
    );
    http.assert_sent(|request| sent_text(request).contains("You summarise one email"));
    Ok(())
}

#[laravel::test(app = app_with_key)]
async fn a_verification_code_never_reaches_a_model(_app: Application) -> laravel::Result<()> {
    let account = inbox().await?;
    let mut otp = stored(
        &account,
        "no-reply@cloud.example",
        "Your verification code",
        "Your verification code is 482913. It expires in 10 minutes.",
        false,
    )
    .await?;
    laravel::model::update!(otp {
        from_name: Some("Sample Cloud".to_owned())
    })
    .await?;
    let http = client::fake().with(
        CHAT,
        client::response().json(reply(r#"{"choice": "digest", "confidence": 0.9}"#)),
    );
    process::process(otp.id).await?;
    http.assert_nothing_sent();
    let otp = reload(&otp).await?;
    assert_eq!(otp.verdict, Some(Verdict::Now));
    assert_eq!(
        otp.summary.as_deref(),
        Some("Code 482913 for Sample Cloud\nExpires in 10 minutes\nYour verification code")
    );
    Ok(())
}

#[laravel::test]
async fn a_bank_alert_becomes_a_pending_expense(_app: Application) -> laravel::Result<()> {
    let account = inbox().await?;
    let today = Timestamp::now()
        .to_zoned_datetime(laravel::time::tz::TimeZone::UTC)
        .date();
    let body = format!(
        "14:05 {} BDT 450.00 purchased at SAMPLE CAFE\nCard No: 4xx***1xx",
        today.strftime("%d-%b-%y")
    );
    let alert = stored(&account, "alerts@bank.example", "Card transaction alert", &body, false).await?;
    process::process(alert.id).await?;

    let expense = Expense::query().first().await?.expect("a pending expense");
    assert_eq!(expense.status, "pending");
    assert_eq!(expense.origin, "email");
    assert_eq!(expense.channel, "mail");
    assert_eq!(expense.amount_minor, 45_000);
    assert_eq!(expense.parser.as_deref(), Some("city_card"));
    assert!(expense.payment_source_id.is_some());

    let alert = reload(&alert).await?;
    assert_eq!(alert.expense_id, Some(expense.id));
    assert_eq!(alert.rule.as_deref(), Some("Sent to Money"));
    assert_eq!(alert.delivery, Delivery::Skipped, "no browser took the expense alert");

    // The same alert again is the same expense.
    let again = stored(&account, "alerts@bank.example", "Card transaction alert", &body, false).await?;
    process::process(again.id).await?;
    assert_eq!(Expense::query().count().await?, 1);
    assert_eq!(reload(&again).await?.expense_id, Some(expense.id));
    Ok(())
}

#[laravel::test(app = app_with_push)]
async fn urgent_mail_alerts_at_once_and_the_digest_lists_the_rest(_app: Application) -> laravel::Result<()> {
    let owner = enrolled_operator().await?;
    subscribed(owner.id).await?;
    never_quiet().await?;
    let http = client::fake().with(PUSH, 201);
    let account = inbox().await?;

    let urgent = stored(
        &account,
        "ops@example.com",
        "Outage: the API is down",
        "Since 10:02.",
        false,
    )
    .await?;
    process::process(urgent.id).await?;
    let urgent = reload(&urgent).await?;
    assert_eq!(urgent.delivery, Delivery::Sent);
    assert!(urgent.delivered_at.is_some());
    http.assert_sent_count(1);

    let photos = stored(&account, "friend@example.com", "Photos", "From the weekend", false).await?;
    let agenda = stored(&account, "team@example.com", "Agenda", "For Thursday", false).await?;
    let old = stored(&account, "friend@example.com", "Old note", "Hi", false).await?;
    let ignored = stored(&account, "news@list.example", "Roundup", "Stories", true).await?;
    for mail in [&photos, &agenda, &old, &ignored] {
        process::process(mail.id).await?;
    }
    let mut old = reload(&old).await?;
    laravel::model::update!(old {
        received_at: Timestamp::now() - 60.hours()
    })
    .await?;

    let since = Timestamp::now() - 48.hours();
    let listed: Vec<u64> = digest::candidates(since).await?.iter().map(|mail| mail.id).collect();
    assert_eq!(
        listed,
        vec![agenda.id, photos.id],
        "pending, worth knowing, recent, newest first"
    );
    let note = digest::notification(&digest::candidates(since).await?, 1);
    assert_eq!(note.title, "2 mails worth a look");
    assert_eq!(note.body, "Agenda · team@example.com\nand 1 more");

    assert_eq!(digest::run(true).await?, 2);
    assert_eq!(reload(&photos).await?.delivery, Delivery::Digested);
    assert_eq!(reload(&old).await?.delivery, Delivery::Pending);
    assert_eq!(digest::run(true).await?, 0, "nothing left to list");

    app::settings::put("mail.alerts", &json!(false), None).await?;
    let held = stored(&account, "ops@example.com", "Security alert", "New sign-in", false).await?;
    process::process(held.id).await?;
    assert_eq!(reload(&held).await?.delivery, Delivery::Pending, "alerts off holds it");
    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test]
async fn the_page_lists_mail_filters_it_and_opens_one(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let account = inbox().await?;
    let plain = stored(&account, "friend@example.com", "Photos", "From the weekend", false).await?;
    let urgent = stored(&account, "ops@example.com", "Action required", "Renew today", false).await?;
    process::process(plain.id).await?;
    process::process(urgent.id).await?;

    app.get(format!("/mail?v=now&open={}", plain.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_ok()
        .assert_inertia()
        .component("Mail/Index")
        .equals("filter", "now")
        .has_count("mails", 1)
        .equals("mails.0.subject", "Action required")
        .equals("counts.all", 2)
        .equals("counts.pending", 2)
        .equals("open.subject", "Photos")
        .equals("open.body", "From the weekend")
        .equals("accounts.0.email", "operator@example.com")
        .equals("alerts", true);

    app.get("/mail")
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_inertia()
        .equals("badges.mail", 1);
    Ok(())
}

#[laravel::test]
async fn actions_propose_a_task_mark_read_archive_and_mute(app: Application) -> laravel::Result<()> {
    let fake = Arc::new(FakeImap::new(1));
    app.swap_as(Arc::clone(&fake) as Arc<dyn Imap>);
    let user = enrolled_operator().await?;
    let account = inbox().await?;
    let mail = stored(
        &account,
        "rafi@northwind.example",
        "Contract review",
        "By tomorrow please",
        false,
    )
    .await?;
    let post = |action: &str| {
        app.post(format!("/mail/{}/{action}", mail.id))
            .acting_as(&user)
            .with_session(passed_session())
    };

    post("task").await.assert_redirect();
    let task = Task::query().first().await?.expect("a proposed task");
    assert_eq!(task.status, TaskStatus::Proposed);
    assert_eq!(task.source_type, TaskSource::Email);
    assert_eq!(task.source_id, Some(mail.id as i64));
    assert_eq!(task.title, "Contract review");
    assert!(
        task.notes
            .as_deref()
            .unwrap()
            .contains(&format!("/mail?open={}", mail.id))
    );
    post("task").await.assert_redirect();
    assert_eq!(Task::query().count().await?, 1, "proposed once");

    post("read").await.assert_redirect();
    assert_eq!(fake.seen(), vec![mail.uid as u32]);
    post("archive").await.assert_redirect();
    assert_eq!(fake.archived(), vec![mail.uid as u32]);
    post("mute").await.assert_redirect();
    let rule = MailRule::query().first().await?.expect("a mute rule");
    assert_eq!(
        (rule.kind, rule.pattern.as_str()),
        (RuleKind::Mute, "rafi@northwind.example")
    );

    fake.fail(Some("NO [UNAVAILABLE] try later"));
    post("read").await.assert_redirect();
    let actions: Vec<String> = reload(&mail)
        .await?
        .action_list()
        .into_iter()
        .map(|a| a.action)
        .collect();
    assert_eq!(
        actions,
        vec!["task", "read", "archive", "mute"],
        "a refused action isn't logged"
    );

    post("explode").await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn an_inbox_is_linked_only_after_the_handshake(app: Application) -> laravel::Result<()> {
    let fake = Arc::new(FakeImap::new(1));
    app.swap_as(Arc::clone(&fake) as Arc<dyn Imap>);
    let user = enrolled_operator().await?;
    let link = |body: Value| {
        app.post("/mail/accounts")
            .acting_as(&user)
            .with_session(passed_session())
            .json(body)
    };

    fake.fail(Some("Sign-in refused: invalid credentials"));
    link(json!({ "email": "me@example.com", "password": "abcd efgh ijkl mnop", "provider": "gmail" }))
        .await
        .assert_invalid(&["connection"]);
    assert_eq!(MailAccount::query().count().await?, 0);

    fake.fail(None);
    link(json!({ "email": "Me@Example.com", "password": "abcd efgh ijkl mnop", "provider": "gmail" }))
        .await
        .assert_redirect();
    let gmail = MailAccount::query().first().await?.expect("linked");
    assert_eq!(gmail.email, "me@example.com");
    assert_eq!((gmail.imap_host.as_str(), gmail.imap_port), ("imap.gmail.com", 993));
    assert_eq!(
        gmail.app_password.as_str(),
        "abcdefghijklmnop",
        "spaces are dropped and the password is encrypted"
    );
    let stored: String = laravel::db::table("mail_accounts")
        .pluck::<String>("app_password")
        .await?
        .remove(0);
    assert!(!stored.contains("abcdefgh"));

    link(json!({ "email": "me@example.com", "password": "x", "provider": "gmail" }))
        .await
        .assert_invalid(&["email"]);
    link(json!({ "email": "desk@example.org", "password": "x", "provider": "imap", "host": "bad host", "port": 0, "encryption": "tls" }))
        .await
        .assert_invalid(&["host", "port", "encryption"]);
    link(json!({ "email": "desk@example.org", "password": "x", "provider": "imap", "host": "mail.example.org", "port": 143, "encryption": "starttls", "validate_cert": false }))
        .await
        .assert_redirect();
    let desk = MailAccount::query()
        .filter(MailAccount::email.eq("desk@example.org"))
        .first()
        .await?
        .unwrap();
    assert_eq!(desk.imap_encryption, MailEncryption::Starttls);
    assert!(!desk.validate_cert);

    app.post(format!("/mail/accounts/{}/enabled", desk.id))
        .acting_as(&user)
        .with_session(passed_session())
        .json(json!({ "enabled": false }))
        .await
        .assert_redirect();
    assert!(!MailAccount::find(desk.id).await?.unwrap().enabled);
    app.delete(format!("/mail/accounts/{}", desk.id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    assert_eq!(MailAccount::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn rules_are_added_and_removed(app: Application) -> laravel::Result<()> {
    let user = enrolled_operator().await?;
    let add = |body: Value| {
        app.post("/mail/rules")
            .acting_as(&user)
            .with_session(passed_session())
            .json(body)
    };
    add(json!({ "kind": "vip", "pattern": " @Northwind.Example " }))
        .await
        .assert_redirect();
    add(json!({ "kind": "vip", "pattern": "@northwind.example" }))
        .await
        .assert_redirect();
    add(json!({ "kind": "block", "pattern": "nonsense" }))
        .await
        .assert_invalid(&["kind", "pattern"]);
    let rules = MailRule::query().get().await?;
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].pattern, "@northwind.example");
    app.delete(format!("/mail/rules/{}", rules[0].id))
        .acting_as(&user)
        .with_session(passed_session())
        .await
        .assert_redirect();
    assert_eq!(MailRule::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn old_mail_is_pruned(_app: Application) -> laravel::Result<()> {
    let account = inbox().await?;
    let mut old = stored(&account, "a@example.com", "Old", "x", false).await?;
    stored(&account, "a@example.com", "New", "x", false).await?;
    laravel::model::update!(old {
        received_at: Timestamp::now() - (31 * 24).hours()
    })
    .await?;
    assert_eq!(mail::prune().await?, 1);
    assert_eq!(MailMessage::query().count().await?, 1);
    Ok(())
}
