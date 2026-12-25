//! Sample SMS data for development and screenshots: `anaya db:seed sms`. Fictional bank texts the
//! scanner reads, a one-time code, a bank text it can't read, and a promotion. The code is marked
//! as delivered without a push, so seeding never notifies a browser.

use laravel::db::{Json, seeder};
use laravel::model::update;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{SmsClass, SmsOutcome};
use crate::sms::{self, Incoming, Stored};

#[seeder]
pub async fn sms() -> laravel::Result<()> {
    let now = Timestamp::now();
    let zone = crate::settings::timezone().await?;
    let today = now.to_zoned_datetime(zone.clone());
    let yesterday = (now - 24.hours()).to_zoned_datetime(zone);

    let texts: Vec<(i64, &str, String)> = vec![
        (
            26,
            "CityBank",
            format!(
                "19:42 {}\nBDT 1,280.00 purchased at RIVERSIDE BISTRO\nCARD NO: 4xx***7xx\nCurrent Balance BDT 18,420.50\nCity Bank",
                yesterday.strftime("%d-%b-%y")
            ),
        ),
        (
            7,
            "bKash",
            format!(
                "Payment of Tk 340.00 to Sunrise Bakery is successful. Balance Tk 2,410.00. TrxID SD4F5G6H7J at {} 09:15",
                today.strftime("%d/%m/%Y")
            ),
        ),
        (
            3,
            "EXAMPLE",
            "Your Example Shop verification code is 615203. It expires in 5 minutes. Don't share it.".into(),
        ),
        (
            2,
            "CityBank",
            "14:05 03-Jan-20\nBDT 450.00 purchased at CORNER CAFE\nCARD NO: 4xx***7xx\nCity Bank".into(),
        ),
        (
            1,
            "FreshMart",
            "Weekend deal! 20% off fruit and vegetables at Fresh Mart until Sunday. Reply STOP to opt out.".into(),
        ),
    ];

    for (hours_ago, sender, text) in texts {
        let at = now - hours_ago.hours();
        let millis = at.as_millisecond();
        let incoming = Incoming {
            text,
            from: Some(sender.to_owned()),
            sim: Some("SIM1".into()),
            power: Some("false".into()),
            network: Some("Wi-Fi".into()),
            sent_stamp: Some(millis),
            received_stamp: Some(millis + 2_000),
            battery: Some(64),
        };
        let Stored::Fresh(mut message) = sms::save(incoming).await? else {
            continue;
        };
        if crate::sms::otp::detect(&message.body).is_some() {
            let outcome = SmsOutcome {
                web_push_sent: Some(false),
                otp_delivery: Some("no_browsers".into()),
                ..SmsOutcome::default()
            };
            update!(message {
                classification: SmsClass::Otp,
                outcome: Some(Json(outcome)),
            })
            .await?;
        } else {
            sms::route::route(message).await?;
        }
    }
    Ok(())
}
