//! Sample Mail data for development and screenshots: `anaya db:seed mail`. One fictional inbox,
//! left disabled so it never connects, with mail in every verdict and a couple of rules.

use laravel::db::seeder;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{
    Delivery, MailAccount, MailEncryption, MailMessage, MailProvider, RuleKind, Verdict, VerdictSource,
};

struct Sample {
    minutes_ago: i64,
    from: (&'static str, &'static str),
    subject: &'static str,
    body: &'static str,
    verdict: Verdict,
    source: VerdictSource,
    confidence: Option<f64>,
    summary: Option<&'static str>,
    rule: Option<&'static str>,
    delivery: Delivery,
    bulk: bool,
}

const SAMPLES: &[Sample] = &[
    Sample {
        minutes_ago: 6,
        from: ("Rafi Ahmed", "rafi@northwind.example"),
        subject: "Contract review needed by tomorrow",
        body: "Hi,\n\nCould you review the attached contract and send your comments by tomorrow at 5 pm? Legal needs them before Friday.\n\nThanks,\nRafi",
        verdict: Verdict::Now,
        source: VerdictSource::Model,
        confidence: Some(0.91),
        summary: Some(
            "Rafi needs your comments on the contract.\nBy tomorrow at 5 pm, before Legal's Friday deadline.",
        ),
        rule: None,
        delivery: Delivery::Pending,
        bulk: false,
    },
    Sample {
        minutes_ago: 25,
        from: ("Sample Cloud", "no-reply@cloud.example"),
        subject: "Your verification code",
        body: "Your verification code is 482913. It expires in 10 minutes.",
        verdict: Verdict::Now,
        source: VerdictSource::Rule,
        confidence: None,
        summary: Some("Code 482913 for Sample Cloud\nExpires in 10 minutes\nYour verification code"),
        rule: None,
        delivery: Delivery::Sent,
        bulk: false,
    },
    Sample {
        minutes_ago: 95,
        from: ("Status Board", "alerts@status.example"),
        subject: "Incident: API latency is high",
        body: "We are investigating elevated latency on the public API. Next update in 30 minutes.",
        verdict: Verdict::Now,
        source: VerdictSource::Fallback,
        confidence: None,
        summary: Some("Elevated latency on the public API is being investigated.\nNext update in 30 minutes."),
        rule: None,
        delivery: Delivery::Sent,
        bulk: false,
    },
    Sample {
        minutes_ago: 140,
        from: ("Maya Chowdhury", "maya@example.com"),
        subject: "Photos from the weekend",
        body: "Here are the photos from Saturday. The one by the lake came out well!",
        verdict: Verdict::Digest,
        source: VerdictSource::Model,
        confidence: Some(0.82),
        summary: Some("Maya shared photos from Saturday.\nNothing needed from you."),
        rule: None,
        delivery: Delivery::Pending,
        bulk: false,
    },
    Sample {
        minutes_ago: 300,
        from: ("Calendar", "calendar@northwind.example"),
        subject: "Updated: Design sync moved to 3 pm",
        body: "The design sync on Thursday moved from 2 pm to 3 pm.",
        verdict: Verdict::Digest,
        source: VerdictSource::Model,
        confidence: Some(0.77),
        summary: Some("Thursday's design sync moved from 2 pm to 3 pm."),
        rule: None,
        delivery: Delivery::Digested,
        bulk: false,
    },
    Sample {
        minutes_ago: 420,
        from: ("Sample Bank", "alerts@bank.example"),
        subject: "Card transaction alert",
        body: "BDT 450.00 purchased at SAMPLE CAFE with your card.",
        verdict: Verdict::Digest,
        source: VerdictSource::Rule,
        confidence: None,
        summary: Some("A pending expense in Money: BDT 450.00 at Sample Cafe"),
        rule: Some("Sent to Money"),
        delivery: Delivery::Skipped,
        bulk: false,
    },
    Sample {
        minutes_ago: 600,
        from: ("Weekly Deals", "deals@shop.example"),
        subject: "This week only: 30% off",
        body: "Our biggest sale of the season starts now.",
        verdict: Verdict::Ignore,
        source: VerdictSource::Rule,
        confidence: None,
        summary: None,
        rule: Some("Bulk mail"),
        delivery: Delivery::Skipped,
        bulk: true,
    },
    Sample {
        minutes_ago: 900,
        from: ("Growth Team", "hello@leads.example"),
        subject: "Quick question about your roadmap",
        body: "I'd love 15 minutes to show you how we can triple your pipeline.",
        verdict: Verdict::Ignore,
        source: VerdictSource::Model,
        confidence: Some(0.88),
        summary: None,
        rule: None,
        delivery: Delivery::Skipped,
        bulk: false,
    },
];

#[seeder]
pub async fn mail() -> laravel::Result<()> {
    let account = create!(MailAccount {
        email: "operator@example.com",
        provider: MailProvider::Imap,
        imap_host: "imap.example.com",
        imap_port: 993,
        imap_encryption: MailEncryption::Ssl,
        validate_cert: true,
        app_password: "not-a-real-password",
        enabled: false,
        poll_seconds: 30,
        last_checked_at: Some(Timestamp::now() - 2.hours()),
        last_error: Some("Sign-in refused: this is a sample inbox.".to_owned()),
    })
    .await?;
    for (index, sample) in SAMPLES.iter().enumerate() {
        let received = Timestamp::now() - sample.minutes_ago.minutes();
        create!(MailMessage {
            mail_account_id: account.id,
            uid: index as i64 + 1,
            message_id: format!("sample-{}@mail.example", index + 1),
            from_email: Some(sample.from.1.to_owned()),
            from_name: Some(sample.from.0.to_owned()),
            subject: Some(sample.subject.to_owned()),
            received_at: received,
            body_excerpt: Some(sample.body.to_owned()),
            bulk: sample.bulk,
            rule: sample.rule.map(str::to_owned),
            verdict: Some(sample.verdict),
            verdict_source: Some(sample.source),
            confidence: sample.confidence,
            summary: sample.summary.map(str::to_owned),
            delivery: sample.delivery,
            delivered_at: matches!(sample.delivery, Delivery::Sent | Delivery::Digested).then_some(received),
        })
        .await?;
    }
    crate::mail::add_rule(RuleKind::Mute, "@shop.example").await?;
    crate::mail::add_rule(RuleKind::Vip, "rafi@northwind.example").await?;
    Ok(())
}
