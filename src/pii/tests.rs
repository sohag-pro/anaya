//! The PHP app's PII shield corpus, with fictional values.

use std::time::{Duration, Instant};

use serde_json::json;

use super::*;

const P1: &str = "01755500101";
const P2: &str = "01855500102";
const P3: &str = "01955500103";
const P4: &str = "01555500104";
const P5: &str = "01655500105";
const SEED_PHONE: &str = "01799500199";

/// Generous for debug builds; release builds run these in well under a second.
const BUDGET: Duration = Duration::from_secs(5);

fn shield() -> PiiShield {
    PiiShield::in_region("BD")
}

fn pairs(shield: &PiiShield) -> Vec<(String, String)> {
    shield
        .map()
        .iter()
        .map(|(token, original)| (token.to_owned(), original.to_owned()))
        .collect()
}

fn owned(entries: &[(&str, &str)]) -> Vec<(String, String)> {
    entries
        .iter()
        .map(|(token, original)| ((*token).to_owned(), (*original).to_owned()))
        .collect()
}

fn mask(shield: &mut PiiShield, text: &str) -> String {
    shield
        .mask(text)
        .unwrap_or_else(|fault| panic!("{text:?} faulted: {fault}"))
}

/// `ascii` digits written in the script whose zero is `zero`.
fn script(ascii: &str, zero: u32) -> String {
    ascii
        .chars()
        .map(|c| match c.to_digit(10) {
            Some(d) => char::from_u32(zero + d).expect("digit exists"),
            None => c,
        })
        .collect()
}

/// A small deterministic generator for the fuzz and fixture text.
struct Rng(u64);

impl Rng {
    fn next(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

#[test]
fn local_and_international_phones() {
    for phone in [P1, "017-5550-0101", "+8801755500101", "8801755500101"] {
        let mut shield = shield();
        let masked = mask(&mut shield, &format!("call me on {phone} tonight"));

        assert_eq!(masked, "call me on ⟦PHONE_1⟧ tonight", "{phone}");
        assert_eq!(pairs(&shield), owned(&[("⟦PHONE_1⟧", phone)]));
        assert_eq!(shield.restore(&masked), format!("call me on {phone} tonight"));
    }
}

#[test]
fn restore_stored_rewraps_private_only() {
    let mut shield = shield();
    let masked = mask(&mut shield, "Pay ||bank pin 4321|| to ann@example.com");

    assert_eq!(
        shield.restore_stored(&masked),
        "Pay ||bank pin 4321|| to ann@example.com"
    );
    assert_eq!(shield.restore(&masked), "Pay bank pin 4321 to ann@example.com");
    assert_eq!(shield.restore_stored("[PRIVATE_1]"), "||bank pin 4321||");
}

#[test]
fn restore_stored_respects_model_written_spans() {
    let cases = [
        ("Paid ||Robin ⟦PRIVATE_1⟧||.", "Paid ||Robin top secret||."),
        ("Paid ||Robin ⟦PRIVATE_1⟧|| now", "Paid ||Robin top secret|| now"),
        ("||⟦PRIVATE_1⟧ loan||, done", "||top secret loan||, done"),
        ("(||⟦PRIVATE_1⟧||)", "(||top secret||)"),
        ("||⟦PRIVATE_1⟧||.", "||top secret||."),
        ("x ⟦PRIVATE_1⟧||secret y", "x ||top secret|| secret y"),
        ("x ⟦PRIVATE_1⟧||||  y", "x ||top secret||  y"),
    ];
    for (reply, expected) in cases {
        let mut shield = shield();
        mask(&mut shield, "x ||top secret|| y");

        let stored = shield.restore_stored(reply);
        assert_eq!(stored, expected, "{reply}");

        let remasked = mask(&mut self::shield(), &stored);
        assert!(!remasked.contains("top secret"), "{reply}");
    }
}

#[test]
fn restore_stored_fuzz_never_faults_or_leaks_private() {
    let mut rng = Rng(20_261_103);
    let fragments = [
        "||",
        "||",
        "|",
        " ",
        " ",
        " ",
        "a",
        "x",
        "1",
        "⟦PHONE_1⟧",
        "⟦PRIVATE_1⟧",
        "⟦EMAIL_9⟧",
        " 01755500101 ",
        " a@example.com ",
        "(",
        ")",
        "⟦",
        "⟧",
        "ক",
        "\n",
        "secret",
        ".",
    ];

    for _ in 0..3000 {
        let mut text = String::new();
        for _ in 0..=rng.next(14) {
            text.push_str(fragments[rng.next(fragments.len())]);
        }
        let mut shield = shield();
        mask(&mut shield, &format!("seed {SEED_PHONE} ||hidden one||"));
        let Ok(masked) = shield.mask(&text) else {
            continue; // the input itself is unmaskable: nothing is stored
        };

        let stored = shield.restore_stored(&masked);
        let remasked = self::shield()
            .mask(&stored)
            .unwrap_or_else(|_| panic!("stored text faults on a fresh mask: {text:?} {masked:?} {stored:?}"));
        assert!(!remasked.contains("hidden one"), "{text:?} {stored:?}");
    }
}

#[test]
fn restore_stored_markers_stay_effective() {
    let mut replies = Vec::new();
    for prev in ["a", "5", "_", "|", ")", "]", "}", "⟧", "ব"] {
        replies.push(format!("x{prev}⟦PRIVATE_1⟧ y"));
    }
    for next in ["a", "5", "_", "|", "(", "[", "{", "⟦", "ব", "s"] {
        replies.push(format!("x ⟦PRIVATE_1⟧{next} y"));
    }
    for reply in [
        "⟦PRIVATE_1⟧⟦PRIVATE_1⟧",
        "[PRIVATE_1][[PRIVATE_1]]",
        "||⟦PRIVATE_1⟧||",
        "x||⟦PRIVATE_1⟧||y",
        "||⟦PRIVATE_1⟧||||⟦PRIVATE_1⟧||",
        "⟦PRIVATE_1⟧⟦PHONE_1⟧",
        "⟦PHONE_1⟧⟦PRIVATE_1⟧",
        "PRIVATE_1.",
        "\"⟦PRIVATE_1⟧\"",
    ] {
        replies.push(reply.to_owned());
    }

    for reply in replies {
        let mut shield = shield();
        mask(&mut shield, &format!("note ||top secret|| ok, ring {P1}"));

        let stored = shield.restore_stored(&reply);
        let mut fresh = self::shield();
        let remasked = mask(&mut fresh, &stored);

        assert!(!remasked.contains("top secret"), "{stored}");
        assert_eq!(
            reply.matches("PRIVATE_1").count(),
            stored.matches("top secret").count(),
            "{stored}"
        );
        // The value is masked again (alone, or inside a model-written span).
        assert!(
            fresh.map().iter().any(|(_, value)| value.contains("top secret")),
            "{stored}"
        );
        // Storing the replayed text again is stable: never nested or garbled.
        assert_eq!(fresh.restore_stored(&remasked), stored, "{reply}");
    }
}

#[test]
fn private_span_swallows_tokens_inside_it() {
    let mut shield = shield();
    assert_eq!(mask(&mut shield, &format!("ring {P1}")), "ring ⟦PHONE_1⟧");

    // A mapped token inside the span: the original holds the real value.
    let masked = mask(&mut shield, "Go to ||house 12 ⟦PHONE_1⟧ road|| now");
    assert_eq!(masked, "Go to ⟦PRIVATE_1⟧ now");
    assert_eq!(shield.restore(&masked), format!("Go to house 12 {P1} road now"));
    assert_eq!(
        shield.restore_stored(&masked),
        format!("Go to ||house 12 {P1} road|| now")
    );
    assert_eq!(mask(&mut shield, &masked), masked);

    // An unmapped literal token inside the span stays literal in the original.
    let mut fresh = self::shield();
    let masked = mask(&mut fresh, "||house 12 ⟦PHONE_4⟧ road||");
    assert_eq!(masked, "⟦PRIVATE_1⟧");
    assert_eq!(fresh.restore(&masked), "house 12 ⟦PHONE_4⟧ road");
    assert_eq!(mask(&mut fresh, P1), "⟦PHONE_1⟧");
}

#[test]
fn cut_stored_never_leaves_an_unclosed_private_span() {
    let text = "Pay ||Robin loan|| now";
    // Short enough: untouched.
    assert_eq!(PiiShield::cut_stored(text, 40), text);
    // The cut lands inside the span: the partial span is dropped.
    assert_eq!(PiiShield::cut_stored(text, 10), "Pay");
    // The cut lands between the closer pipes.
    assert_eq!(PiiShield::cut_stored(text, 17), "Pay");
    // Right after the closer: kept whole.
    assert_eq!(PiiShield::cut_stored(text, 18), "Pay ||Robin loan||");
    // Earlier closed spans survive; only the trailing partial one goes.
    assert_eq!(PiiShield::cut_stored("||a b|| and ||c d e f||", 15), "||a b|| and");
    // Literal pipes are left alone.
    assert_eq!(PiiShield::cut_stored("a || b and a||b and more", 15), "a || b and a||b");

    for max in 1..=40 {
        let cut = PiiShield::cut_stored("x ||Robin loan|| y ||vault pin 4321|| z", max);
        let masked = mask(&mut shield(), &cut);
        assert!(!masked.contains("Robin"), "{max}");
        assert!(!masked.contains("vault"), "{max}");
        assert!(cut.chars().count() <= max);
    }
}

#[test]
fn email_masked() {
    let mut shield = shield();
    let masked = mask(&mut shield, "Mail Sam.R+ops@Mail.Example.com, then ping.");

    assert_eq!(masked, "Mail ⟦EMAIL_1⟧, then ping.");
    assert_eq!(shield.restore(&masked), "Mail Sam.R+ops@Mail.Example.com, then ping.");
}

#[test]
fn explicit_private_strips_delimiters_on_restore() {
    let mut shield = shield();
    let masked = mask(&mut shield, "Meet at ||House 12, Road 5, Elm Park|| at noon");

    assert_eq!(masked, "Meet at ⟦PRIVATE_1⟧ at noon");
    assert_eq!(pairs(&shield), owned(&[("⟦PRIVATE_1⟧", "House 12, Road 5, Elm Park")]));
    assert_eq!(shield.restore(&masked), "Meet at House 12, Road 5, Elm Park at noon");
}

#[test]
fn mapped_originals_are_masked_with_their_token() {
    let mut shield = shield();
    mask(
        &mut shield,
        "gate ||4471|| then ||4471 blue gate||, mail Bob@Example.com, ||Ab||",
    );

    // A restored reply carries the bare originals: they reuse their tokens. Under 3 chars (`Ab`)
    // is too common to match bare; typed in ||…|| it still masks.
    assert_eq!(
        mask(&mut shield, "use 4471 blue gate or 4471; bob@example.COM Ab"),
        "use ⟦PRIVATE_2⟧ or ⟦PRIVATE_1⟧; ⟦EMAIL_1⟧ Ab"
    );
    // PRIVATE is case-sensitive and letter/digit-bounded.
    assert_eq!(
        mask(&mut shield, "4471 Blue Gate, ab, Abc, x44712"),
        "⟦PRIVATE_1⟧ Blue Gate, ab, Abc, x44712"
    );
    // A mapped original beats a pattern detector on the same span.
    mask(&mut shield, &format!("||{P1}||"));
    assert_eq!(mask(&mut shield, &format!("ring {P1}!")), "ring ⟦PRIVATE_4⟧!");
    assert_eq!(mask(&mut shield, "||Ab|| and Ab"), "⟦PRIVATE_3⟧ and Ab");
    assert_eq!(
        shield
            .map()
            .iter()
            .filter(|(token, _)| token.starts_with("⟦PRIVATE_"))
            .count(),
        4
    );
}

#[test]
fn mask_is_idempotent() {
    let corpus = [
        format!("call {P1}||x"),
        "mail bob@example.com||x".to_owned(),
        "card 4111 1111 1111 1111||x".to_owned(),
        format!("see x||{P1} now"),
        "see x||bob@example.com now".to_owned(),
        format!("||gate 4471|| {P1}||x"),
        "x||⟦PHONE_9⟧ and y|| ⟦EMAIL_9⟧".to_owned(),
        "Meet at ||House 12, Road 5|| at noon".to_owned(),
        format!("||call {P1} now|| ok"),
        "a || b and a||b and |a||b|".to_owned(),
    ];
    for text in corpus {
        let mut shield = shield();
        let once = mask(&mut shield, &text);

        assert_eq!(mask(&mut shield, &once), once, "{text}");
        assert_eq!(
            mask(&mut self::shield(), &once),
            once,
            "a fresh shield must not change {text}"
        );
    }
}

#[test]
fn luhn_card_vs_random_digits() {
    let mut shield = shield();

    assert_eq!(mask(&mut shield, "card 4111 1111 1111 1111 ok"), "card ⟦CARD_1⟧ ok");
    assert_eq!(mask(&mut shield, "card 5500-0000-0000-0004 ok"), "card ⟦CARD_2⟧ ok");
    // Same length, fails Luhn.
    assert_eq!(
        mask(&mut shield, "ref 4111 1111 1111 1112 ok"),
        "ref 4111 1111 1111 1112 ok"
    );
    // Luhn-valid but first digit outside 2 to 6.
    assert_eq!(mask(&mut shield, "ref 7992739871300 ok"), "ref 7992739871300 ok");
}

#[test]
fn ms_epoch_not_card() {
    let mut shield = shield();

    // 1712345678121 is a 13-digit ms epoch that happens to pass Luhn.
    let text = "at 1712345678121 and 1730000000000";
    assert_eq!(mask(&mut shield, text), text);
    assert!(shield.map().is_empty());
}

#[test]
fn bare_ten_digit_id_needs_cue() {
    let mut shield = shield();

    assert_eq!(mask(&mut shield, "ts 1712345678 done"), "ts 1712345678 done");
    assert_eq!(mask(&mut shield, "NID: 1712345678"), "NID: ⟦ID_1⟧");
    assert_eq!(mask(&mut shield, "a/c no. 1234567890123"), "a/c no. ⟦ID_2⟧");
    assert_eq!(
        mask(&mut shield, "Passport number is 19901234567890123"),
        "Passport number is ⟦ID_3⟧"
    );
    // Cue ends more than 20 chars before the number. A fresh shield: a value already mapped is
    // masked wherever it appears again.
    let text = "account was opened long ago, 1712345678";
    assert_eq!(mask(&mut self::shield(), text), text);
}

#[test]
fn iban_requires_checksum() {
    let mut shield = shield();

    assert_eq!(
        mask(&mut shield, "pay GB82 WEST 1234 5698 7654 32 now"),
        "pay ⟦IBAN_1⟧ now"
    );
    assert_eq!(mask(&mut shield, "pay DE89370400440532013000"), "pay ⟦IBAN_2⟧");
    let text = "pay GB82 WEST 1234 5698 7654 33 now";
    assert_eq!(mask(&mut shield, text), text);
}

#[test]
fn epochs_dates_and_markers_untouched() {
    let text = "ts 1712345678, ms 1712345678123, on 2026-11-03 at 14:00, PR #12345, C-1212, \
                [[note:7]] [task:12] limit 87% used, 5h window 42%.";
    let mut shield = shield();

    assert_eq!(mask(&mut shield, text), text);
    assert!(shield.map().is_empty());
}

#[test]
fn same_value_same_token_within_shield() {
    let mut shield = shield();

    let masked = mask(
        &mut shield,
        &format!("a@example.com then {P1} then A@EXAMPLE.COM then {P2}"),
    );

    assert_eq!(masked, "⟦EMAIL_1⟧ then ⟦PHONE_1⟧ then ⟦EMAIL_1⟧ then ⟦PHONE_2⟧");
    assert_eq!(mask(&mut shield, &format!("again {P1}")), "again ⟦PHONE_1⟧");
    // Restore gives back the first-seen original.
    assert_eq!(shield.restore("⟦EMAIL_1⟧"), "a@example.com");
}

#[test]
fn same_phone_different_format_same_token() {
    let mut shield = shield();

    let masked = mask(&mut shield, &format!("{P1} / +880 1755-500101 / 8801755500101"));

    assert_eq!(masked, "⟦PHONE_1⟧ / ⟦PHONE_1⟧ / ⟦PHONE_1⟧");
    assert_eq!(pairs(&shield), owned(&[("⟦PHONE_1⟧", P1)]));
}

#[test]
fn remask_leaves_tokens_alone() {
    let mut shield = shield();
    let once = mask(&mut shield, &format!("call {P1} or mail x@example.org"));
    let map = shield.map().clone();

    assert_eq!(mask(&mut shield, &once), once);
    assert_eq!(shield.map(), &map);

    let mut fresh = self::shield();
    assert_eq!(mask(&mut fresh, &once), once);
    assert!(fresh.map().is_empty());
}

#[test]
fn remask_fresh_shield_numbers_past_existing_tokens() {
    let mut fresh = shield();
    let text = format!("old ⟦PHONE_1⟧ ⟦PHONE_3⟧ new {P1} {P2} mail x@example.org");

    let masked = mask(&mut fresh, &text);

    // Lowest numbers not taken by a literal token in the text.
    assert_eq!(masked, "old ⟦PHONE_1⟧ ⟦PHONE_3⟧ new ⟦PHONE_2⟧ ⟦PHONE_4⟧ mail ⟦EMAIL_1⟧");
    assert_eq!(fresh.restore(&masked), text);
}

#[test]
fn new_tokens_never_collide_with_top_literal_tokens() {
    let mut shield = shield();
    let text = format!("a ⟦PHONE_999998⟧ b ⟦PHONE_999999⟧ call {P1}");

    let masked = mask(&mut shield, &text);

    assert_eq!(masked, "a ⟦PHONE_999998⟧ b ⟦PHONE_999999⟧ call ⟦PHONE_1⟧");
    assert_eq!(shield.restore(&masked), text);
}

#[test]
fn high_literal_token_does_not_exhaust_numbers() {
    let mut shield = shield();
    let text = format!("x ⟦PHONE_999998⟧ {P1} {P2} {P3} {P4}");

    let masked = mask(&mut shield, &text);

    assert_eq!(masked, "x ⟦PHONE_999998⟧ ⟦PHONE_1⟧ ⟦PHONE_2⟧ ⟦PHONE_3⟧ ⟦PHONE_4⟧");
    assert_eq!(shield.restore(&masked), text);
    assert_eq!(mask(&mut shield, P5), "⟦PHONE_5⟧");
}

#[test]
fn literal_token_seen_earlier_is_never_reused() {
    let mut shield = shield();
    let first = format!("lit ⟦PHONE_1⟧ and {P1}");

    let masked_first = mask(&mut shield, &first);
    let masked_second = mask(&mut shield, &format!("then {P2}"));

    assert_eq!(masked_first, "lit ⟦PHONE_1⟧ and ⟦PHONE_2⟧");
    assert_eq!(masked_second, "then ⟦PHONE_3⟧");
    assert_eq!(shield.restore(&masked_first), first);
}

#[test]
fn restore_tolerant_forms() {
    let mut shield = shield();
    mask(&mut shield, P1);

    for form in [
        "⟦PHONE_1⟧",
        "[PHONE_1]",
        "[[PHONE_1]]",
        "PHONE_1",
        "⟦PHONE_1]",
        "[⟦PHONE_1⟧]",
    ] {
        assert_eq!(
            shield.restore(&format!("call {form}.")),
            format!("call {P1}."),
            "{form}"
        );
    }
    // Word-bounded bare form only.
    assert_eq!(shield.restore("XPHONE_1"), "XPHONE_1");
}

#[test]
fn unknown_token_left_as_is() {
    let mut shield = shield();
    mask(&mut shield, P1);

    assert_eq!(
        shield.restore("call ⟦PHONE_1⟧ or ⟦PHONE_9⟧"),
        format!("call {P1} or ⟦PHONE_9⟧")
    );
}

#[test]
fn contains_token_fails_closed() {
    for text in [
        "⟦PHONE_1⟧",
        "[EMAIL_2]",
        "[[ADDR_3]]",
        "order ID_12",
        "x ⟦PRIVATE_999999⟧",
    ] {
        assert!(PiiShield::contains_token(text), "{text}");
    }
    for text in ["plain text", "XID_12", "ID_", "REF_3"] {
        assert!(!PiiShield::contains_token(text), "{text}");
    }
}

#[test]
fn restore_deep_json() {
    let mut shield = shield();
    mask(&mut shield, &format!("he said \"hi\" ||say \"hi\" \\ bye|| and {P1}"));

    let decoded = json!({"title": "Call ⟦PHONE_1⟧", "items": [{"note": "[[PRIVATE_1]]", "n": 3}], "ok": true});

    assert_eq!(
        shield.restore_deep(decoded),
        json!({"title": format!("Call {P1}"), "items": [{"note": "say \"hi\" \\ bye", "n": 3}], "ok": true})
    );
    assert_eq!(shield.restore_deep(Value::Null), Value::Null);
}

#[test]
fn mask_deep_masks_leaves_not_keys() {
    let mut shield = shield();

    assert_eq!(
        shield
            .mask_deep(json!({"a@example.com": {"phone": P1, "n": 5}}))
            .unwrap(),
        json!({"a@example.com": {"phone": "⟦PHONE_1⟧", "n": 5}})
    );
    assert!(shield.mask_deep(json!(["||open"])).is_err());
}

#[test]
fn phone_after_multibyte_text() {
    let mut shield = shield();

    let masked = mask(&mut shield, &format!("⟦EMAIL_2⟧ বন্ধু — নম্বর {P1} দিন"));

    assert_eq!(masked, "⟦EMAIL_2⟧ বন্ধু — নম্বর ⟦PHONE_1⟧ দিন");
}

#[test]
fn fault_message_never_contains_input() {
    let fault = shield().mask(&format!("||secret {P1} and a@example.com")).unwrap_err();
    assert_eq!(fault.reason(), "unterminated private span");
    assert!(!fault.to_string().contains(P1));
    assert!(!fault.to_string().contains("a@example.com"));

    let fault = PiiShield::in_region("ZZ").mask(P1).unwrap_err();
    assert_eq!(fault.reason(), "unknown phone region");
}

#[test]
fn region_reads_national_numbers() {
    // A national BD number is not a valid number elsewhere; international ones always are.
    let text = format!("{P1} or +880 1755-500101 or +44 20 7946 0958");
    let masked = mask(&mut PiiShield::in_region("GB"), &text);
    assert_eq!(masked, format!("{P1} or ⟦PHONE_1⟧ or ⟦PHONE_2⟧"));

    let masked = mask(&mut PiiShield::in_region("GB"), "ring 020 7946 0958");
    assert_eq!(masked, "ring ⟦PHONE_1⟧");
}

/// About 200 KB of order-ledger HTML: timestamps, ids, SKUs, prices and dates, with three phones.
fn ledger_html(phones: &[&str]) -> String {
    let mut rng = Rng(7_777);
    let mut html = format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>Order ledger</title></head>\n<body>\n\
         <header><p>Support hotline: {}</p></header>\n<table class=\"ledger\">\n",
        phones[0]
    );
    let mut row = 0;
    while html.len() < 205 * 1024 {
        row += 1;
        let ts = 1_750_000_000 + rng.next(50_000_000);
        html.push_str(&format!(
            "<tr data-row=\"{row}\" data-ts=\"{ts}\" data-ms=\"{ts}{:03}\"><td>#{}</td><td>SKU-{}-{:02}</td>\
             <td>{}</td><td>৳{},{:03}.{:02}</td><td>2026-{:02}-{:02} {:02}:{:02}</td></tr>\n",
            rng.next(1000),
            100_000_000 + rng.next(900_000_000),
            1000 + rng.next(9000),
            rng.next(100),
            1 + rng.next(40),
            1 + rng.next(9),
            rng.next(1000),
            rng.next(100),
            1 + rng.next(12),
            1 + rng.next(28),
            rng.next(24),
            rng.next(60),
        ));
        if row == 300 {
            html.push_str(&format!("<tr><td colspan=\"5\">Courier: {}</td></tr>\n", phones[1]));
        }
        if row == 800 {
            html.push_str(&format!("<tr><td colspan=\"5\">Night desk {}</td></tr>\n", phones[2]));
        }
    }
    html.push_str("</table>\n</body></html>\n");
    html
}

#[test]
fn mask_200kb_html_under_budget() {
    let phones = [P1, "+880 1855-500102", P3];
    let html = ledger_html(&phones);
    assert!(html.len() >= 200 * 1024);

    let mut shield = shield();
    let start = Instant::now();
    let masked = mask(&mut shield, &html);

    assert!(start.elapsed() < BUDGET, "took {:?}", start.elapsed());
    for phone in phones {
        assert!(html.contains(phone));
        assert!(!masked.contains(phone), "{phone}");
    }
    assert_eq!(shield.restore(&masked), html);
}

#[test]
fn mask_200kb_single_line_json_under_budget() {
    let mut rng = Rng(424_242);
    let phones: Vec<String> = (0..8).map(|i| format!("0170100{:04}", i * 7)).collect();
    let mut items = Vec::new();
    let mut length = 0;
    let mut i = 0;
    while length < 205 * 1024 {
        let mut item = format!(
            "{{\"id\":{},\"ts\":{},\"price\":{}.{:02},\"qty\":{},\"at\":\"{:02}:{:02}\"",
            100_000_000 + rng.next(900_000_000),
            1_700_000_000 + i * 37,
            rng.next(10_000),
            rng.next(100),
            1 + rng.next(40),
            i % 24,
            i % 60
        );
        if i % 250 == 0 && i / 250 < phones.len() {
            item.push_str(&format!(",\"ph\":\"{}\"", phones[i / 250]));
        }
        item.push('}');
        length += item.len() + 1;
        items.push(item);
        i += 1;
    }
    let json = format!("[{}]", items.join(","));
    assert!(!json.contains('\n'));
    assert_eq!(json.matches("\"ph\":").count(), 8);

    let mut shield = shield();
    let start = Instant::now();
    let masked = mask(&mut shield, &json);

    assert!(start.elapsed() < BUDGET, "took {:?}", start.elapsed());
    for phone in &phones {
        assert!(!masked.contains(phone.as_str()), "{phone}");
    }
    assert_eq!(shield.restore(&masked), json);
}

#[test]
fn cut_drops_trailing_partial_token() {
    let masked = "call ⟦PHONE_12⟧ now";

    assert_eq!(PiiShield::cut(masked, 8), "call ");
    assert_eq!(PiiShield::cut(masked, 15), "call ⟦PHONE_12⟧");
    assert_eq!(PiiShield::cut(masked, 17), "call ⟦PHONE_12⟧ n");
    assert_eq!(PiiShield::cut("ab", 10), "ab");
}

#[test]
fn cut_tail_drops_leading_partial_token() {
    let masked = "call ⟦PHONE_12⟧ now ⟦EMAIL_1⟧";

    assert_eq!(PiiShield::cut_tail(masked, 14), " now ⟦EMAIL_1⟧");
    assert_eq!(PiiShield::cut_tail(masked, 24), "⟦PHONE_12⟧ now ⟦EMAIL_1⟧");
    assert_eq!(PiiShield::cut_tail(masked, 4), "");
    assert_eq!(PiiShield::cut_tail(masked, 11), "w ⟦EMAIL_1⟧");
    assert_eq!(PiiShield::cut_tail(masked, 100), masked);
    assert_eq!(PiiShield::cut_tail(masked, 0), "");
}

#[test]
fn phone_after_number_dense_line_masked() {
    let mut rng = Rng(7);
    let six_digit: Vec<String> = (0..300).map(|_| (100_000 + rng.next(900_000)).to_string()).collect();
    let small: Vec<String> = (1..=600).map(|n| n.to_string()).collect();
    let lines = [
        format!("prices {} call {P1}", "1234.56, ".repeat(300)),
        format!("{}{P1}", "01:01 ".repeat(500)),
        format!("{} {P1}", small.join(" ")),
        format!("{} {P1}", six_digit.join(" ")),
    ];
    for text in lines {
        let masked = mask(&mut shield(), &text);

        assert!(!masked.contains(P1), "{}", &text[..40]);
        assert!(masked.contains("⟦PHONE_1⟧"), "{}", &text[..40]);
    }
}

#[test]
fn phone_after_long_padding_never_cut() {
    for pad in [" ", "-", "."] {
        for k in [1000, 1020, 4088, 4090, 8180] {
            let text = format!("x{}{P1} y", pad.repeat(k));
            let masked = mask(&mut shield(), &text);

            assert!(!masked.contains(P1), "{pad:?} {k}");
            assert!(masked.contains("⟦PHONE_1⟧"), "{pad:?} {k}");
        }
    }
}

#[test]
fn bangla_digit_phones() {
    let mut shield = shield();
    let bangla = |ascii: &str| script(ascii, 0x09E6);

    assert_eq!(mask(&mut shield, &bangla(P1)), "⟦PHONE_1⟧");
    let masked = mask(&mut shield, &format!("বন্ধুর নম্বর {}, আর অফিস {P1} দিন", bangla(P2)));
    assert_eq!(masked, "বন্ধুর নম্বর ⟦PHONE_2⟧, আর অফিস ⟦PHONE_1⟧ দিন");
    assert_eq!(shield.restore("⟦PHONE_1⟧"), bangla(P1));
    assert_eq!(shield.restore("নম্বর ⟦PHONE_2⟧"), format!("নম্বর {}", bangla(P2)));
}

#[test]
fn phone_glued_to_latin_letters() {
    for prefix in ["Ph", "Mobile", "tel", "Mob:"] {
        assert_eq!(
            mask(&mut shield(), &format!("{prefix}{P1} ok")),
            format!("{prefix}⟦PHONE_1⟧ ok"),
            "{prefix}"
        );
    }

    assert_eq!(mask(&mut shield(), &format!("x@example.io{P1}")), "⟦EMAIL_1⟧⟦PHONE_1⟧");
}

#[test]
fn explicit_private_multiline_pipe_and_long_spans() {
    let mut shield = shield();

    assert_eq!(
        mask(&mut shield, "at ||House 12\nRoad 5\nElm Park|| ok"),
        "at ⟦PRIVATE_1⟧ ok"
    );
    assert_eq!(shield.restore("⟦PRIVATE_1⟧"), "House 12\nRoad 5\nElm Park");

    assert_eq!(mask(&mut shield, "pin ||a|b||"), "pin ⟦PRIVATE_2⟧");
    assert_eq!(shield.restore("⟦PRIVATE_2⟧"), "a|b");

    let long = "secret ".repeat(86).trim_end().to_owned(); // 601 chars
    assert_eq!(mask(&mut shield, &format!("x ||{long}|| y")), "x ⟦PRIVATE_3⟧ y");
    assert_eq!(shield.restore("⟦PRIVATE_3⟧"), long);

    let longest = "ক".repeat(4000);
    assert_eq!(mask(&mut shield, &format!("||{longest}||")), "⟦PRIVATE_4⟧");
}

#[test]
fn unterminated_private_span_faults() {
    let over = format!("||{}||", "a".repeat(4001));
    for text in [
        format!("||open only {P1}"),
        "||secret".to_owned(),
        over,
        "||abc ||".to_owned(),
    ] {
        let fault = shield().mask(&text).unwrap_err();
        assert_eq!(fault.reason(), "unterminated private span", "{text:.20}");
    }
}

#[test]
fn spaced_pipes_are_literal_text() {
    for text in ["if (a || b) return;", "a || b || c", "x ||\n", "|| spaced ||", "end ||"] {
        let mut shield = shield();
        assert_eq!(mask(&mut shield, text), text, "{text:?}");
        assert!(shield.map().is_empty());
    }

    let mut shield = shield();
    assert_eq!(
        mask(&mut shield, "at ||House 12\nRoad 5|| and a || b"),
        "at ⟦PRIVATE_1⟧ and a || b"
    );
    assert_eq!(shield.restore("⟦PRIVATE_1⟧"), "House 12\nRoad 5");
}

#[test]
fn unspaced_pipes_in_code_are_literal() {
    for text in [
        "a||b",
        "if (x||y) {}",
        "cmd1||cmd2",
        "[ -f x ]||exit 1",
        "{\"a\":\"x||y\"}",
        "|a||b|",
        "x = a||b||c;",
        "echo a|| echo b",
    ] {
        let mut shield = shield();
        assert_eq!(mask(&mut shield, text), text, "{text}");
        assert!(shield.map().is_empty(), "{text}");
    }

    let mut shield = shield();
    assert_eq!(mask(&mut shield, "foo ||bar|| baz"), "foo ⟦PRIVATE_1⟧ baz");
    assert_eq!(mask(&mut shield, "(||House 12\nRoad 5||)"), "(⟦PRIVATE_2⟧)");
    assert_eq!(shield.restore("⟦PRIVATE_2⟧"), "House 12\nRoad 5");
}

#[test]
fn other_digit_script_phones() {
    let cases = [
        ("arabic-indic", script(P1, 0x0660)),
        ("arabic-indic intl", script("+8801755500101", 0x0660)),
        ("extended arabic-indic", script(P1, 0x06F0)),
        ("devanagari", script(P1, 0x0966)),
        ("fullwidth", script(P1, 0xFF10)),
    ];
    for (name, phone) in cases {
        let mut shield = shield();
        assert_eq!(
            mask(&mut shield, &format!("call {phone} now")),
            "call ⟦PHONE_1⟧ now",
            "{name}"
        );
        assert_eq!(
            shield.restore("call ⟦PHONE_1⟧ now"),
            format!("call {phone} now"),
            "{name}"
        );
    }

    let mut shield = shield();
    let text = format!("{} {} {}", script(P1, 0x0660), script(P1, 0x09E6), script(P1, 0xFF10));
    assert_eq!(mask(&mut shield, &text), "⟦PHONE_1⟧ ⟦PHONE_1⟧ ⟦PHONE_1⟧");
}

#[test]
fn two_ids_after_one_cue() {
    let mut shield = shield();

    assert_eq!(mask(&mut shield, "NID 1234567890 1234567890123"), "NID ⟦ID_1⟧ ⟦ID_2⟧");
    assert_eq!(mask(&mut shield, "NID 9876543210-1234567890"), "NID ⟦ID_3⟧-⟦ID_1⟧");
    assert_eq!(
        mask(&mut shield, "account 1234567890 9876543210"),
        "account ⟦ID_1⟧ ⟦ID_3⟧"
    );
}

#[test]
fn max_reserved_token_does_not_overflow_counter() {
    let mut shield = shield();
    let text = format!("ref ⟦PHONE_999999⟧ call {P1}");

    let masked = mask(&mut shield, &text);

    assert!(
        Regex::new(r"\Aref ⟦PHONE_999999⟧ call ⟦PHONE_[0-9]{1,6}⟧\z")
            .unwrap()
            .is_match(&masked)
    );
    assert_eq!(shield.restore(&masked), text);
}

#[test]
fn long_plus_digit_run_is_fast() {
    let text = format!("+{}", "1 ".repeat(20_000));

    let start = Instant::now();
    mask(&mut shield(), &text);

    assert!(start.elapsed() < BUDGET, "took {:?}", start.elapsed());
}

#[test]
fn oversized_token_number_not_reserved() {
    let mut shield = shield();
    let text = "x ⟦PHONE_8801755500101⟧ y";

    let masked = mask(&mut shield, text);

    assert!(!masked.contains("8801755500101"));
    assert_eq!(shield.restore(&masked), text);
}

#[test]
fn nid_with_separators_after_cue() {
    let mut shield = shield();

    assert_eq!(mask(&mut shield, "NID 123 456 7890"), "NID ⟦ID_1⟧");
    assert_eq!(mask(&mut shield, "NID: 1234-567-890 ok"), "NID: ⟦ID_2⟧ ok");
    assert_eq!(shield.restore("NID: ⟦ID_2⟧"), "NID: 1234-567-890");
    // No cue, fresh shield (a mapped value is masked anywhere).
    assert_eq!(mask(&mut self::shield(), "ts 123 456 7890"), "ts 123 456 7890");
    assert_eq!(mask(&mut shield, "ts 123 456 7890"), "ts ⟦ID_1⟧");
}

#[test]
fn known_values_masked() {
    let known = vec![
        Known::new(Kind::Phone, "+8801855500102"),
        Known::new(Kind::Email, "Sam@Corp.Example"),
        Known::new(Kind::Addr, "House 12, Road 5"),
        Known::new(Kind::Addr, "Elm Park R/A"),
        Known::new(Kind::Addr, "EP-1209"),
    ];
    let mut shield = shield().with_known(known);
    let text = format!("Ping sam@corp.example or {P2} at house 12,  road 5 near ELM PARK R/A (EP-1209).");

    let masked = mask(&mut shield, &text);

    assert_eq!(
        masked,
        "Ping ⟦EMAIL_1⟧ or ⟦PHONE_1⟧ at ⟦ADDR_1⟧ near ⟦ADDR_2⟧ (⟦ADDR_3⟧)."
    );
    assert_eq!(shield.restore(&masked), text);
    // Word boundaries: an embedded value is not a match.
    let text = "XHouse 12, Road 5 and Elm Park R/Abc";
    assert_eq!(mask(&mut shield, text), text);
    // The longest value is the mapped original with its double space.
    assert_eq!(shield.longest_original(), "house 12,  road 5".len());
}

#[test]
fn short_and_short_numeric_known_values_skipped() {
    let known = vec![
        Known::new(Kind::Phone, "12345"),
        Known::new(Kind::Addr, "Rd"),
        Known::new(Kind::Addr, " Lane 4B "),
        Known::new(Kind::Addr, "1209"),
        Known::new(Kind::Addr, "123456"),
    ];

    assert_eq!(
        mask(
            &mut shield().with_known(known),
            "codes 12345 Rd 1209 then Lane 4B and 123456"
        ),
        "codes 12345 Rd 1209 then ⟦ADDR_1⟧ and ⟦ADDR_2⟧"
    );
}

#[test]
fn known_values_beat_detectors_and_lose_to_private_spans() {
    let mut shield = shield().with_known(vec![Known::new(Kind::Addr, "Gate 4471")]);

    assert_eq!(
        mask(&mut shield, "at Gate 4471 or ||Gate 4471 rear||"),
        "at ⟦ADDR_1⟧ or ⟦PRIVATE_1⟧"
    );
}

#[test]
fn same_value_same_token_across_turns() {
    let mut first = shield();
    assert_eq!(
        mask(&mut first, &format!("call {P1} or a@corp.example")),
        "call ⟦PHONE_1⟧ or ⟦EMAIL_1⟧"
    );
    let stored = first.merge(&PiiMap::new()).unwrap();
    let json = serde_json::to_string(&stored).unwrap();
    assert_eq!(
        json,
        format!("{{\"⟦PHONE_1⟧\":\"{P1}\",\"⟦EMAIL_1⟧\":\"a@corp.example\"}}")
    );

    let mut second = shield().with_map(serde_json::from_str(&json).unwrap());
    assert_eq!(
        mask(&mut second, &format!("{P2} then +880{} and A@Corp.Example", &P1[1..])),
        "⟦PHONE_2⟧ then ⟦PHONE_1⟧ and ⟦EMAIL_1⟧"
    );
    // The first-seen original restores.
    assert_eq!(second.restore("⟦PHONE_1⟧"), P1);
    let stored = second.merge(&stored).unwrap();

    assert_eq!(
        stored.iter().collect::<Vec<_>>(),
        vec![("⟦PHONE_1⟧", P1), ("⟦EMAIL_1⟧", "a@corp.example"), ("⟦PHONE_2⟧", P2)]
    );
}

#[test]
fn merge_renumbers_concurrent_maps() {
    let mut a = shield();
    let mut b = shield();

    assert_eq!(
        mask(&mut a, &format!("{P1} shared@corp.example")),
        "⟦PHONE_1⟧ ⟦EMAIL_1⟧"
    );
    assert_eq!(
        mask(&mut b, &format!("{P2} {P1} shared@corp.example")),
        "⟦PHONE_1⟧ ⟦PHONE_2⟧ ⟦EMAIL_1⟧"
    );

    let stored = a.merge(&PiiMap::new()).unwrap();

    // The turn restores with its own map before merging.
    assert_eq!(b.restore("⟦PHONE_1⟧ ⟦PHONE_2⟧"), format!("{P2} {P1}"));
    let stored = b.merge(&stored).unwrap();

    // Stored values keep their token; B's colliding value is renumbered.
    let expected = vec![
        ("⟦PHONE_1⟧", P1),
        ("⟦EMAIL_1⟧", "shared@corp.example"),
        ("⟦PHONE_2⟧", P2),
    ];
    assert_eq!(stored.iter().collect::<Vec<_>>(), expected);

    // B's map is now the merged one, so later turns agree.
    assert_eq!(b.map().iter().collect::<Vec<_>>(), expected);
    assert_eq!(mask(&mut b, &format!("{P2} {P1}")), "⟦PHONE_2⟧ ⟦PHONE_1⟧");
    assert_eq!(b.restore("⟦PHONE_2⟧"), P2);

    // A third value from A, merged after B, takes the next free number.
    assert_eq!(mask(&mut a, P3), "⟦PHONE_2⟧");
    let stored = a.merge(&stored).unwrap();
    assert_eq!(stored.get("⟦PHONE_3⟧"), Some(P3));
    assert_eq!(stored.len(), 4);
}

#[test]
fn malformed_maps_are_rejected() {
    for json in [
        r#"{"⟦PHONE_0⟧":"x"}"#,
        r#"{"PHONE_1":"x"}"#,
        r#"{"⟦PHONE_1⟧":""}"#,
        r#"{"⟦NAME_1⟧":"x"}"#,
        r#"{"⟦PHONE_1⟧":3}"#,
        r#"["⟦PHONE_1⟧"]"#,
    ] {
        assert!(serde_json::from_str::<PiiMap>(json).is_err(), "{json}");
    }
    let map: PiiMap = serde_json::from_str(r#"{"⟦PRIVATE_2⟧":"x y","⟦ID_1⟧":"1234567890"}"#).unwrap();
    assert_eq!(map.len(), 2);
    assert_eq!(
        serde_json::to_string(&map).unwrap(),
        r#"{"⟦PRIVATE_2⟧":"x y","⟦ID_1⟧":"1234567890"}"#
    );
}
