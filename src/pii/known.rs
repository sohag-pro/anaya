//! Known values from People: channels and address lines that are masked wherever they appear.

use std::collections::HashSet;

use crate::models::{PersonAddress, PersonChannel};

use super::Kind;
use super::text::{count_numbers, has_letter, php_trim_char};

/// Channel kinds whose values are personal, with the token kind each masks as. Public handles
/// (GitHub, X, Telegram, LinkedIn, links) are never known values.
const KNOWN_CHANNEL_KINDS: [(&str, Kind); 4] = [
    ("email", Kind::Email),
    ("phone", Kind::Phone),
    ("whatsapp", Kind::Phone),
    ("signal", Kind::Phone),
];

/// A value the shield masks wherever it appears, case-insensitively and letter/digit bounded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub kind: Kind,
    pub value: String,
}

impl Known {
    pub fn new(kind: Kind, value: impl Into<String>) -> Self {
        Self {
            kind,
            value: value.into(),
        }
    }
}

/// Trims the values, skips those under 4 characters and those with no letter and under 6
/// digits, drops repeats (same kind, any case) and orders the rest longest first.
pub(crate) fn prepare(values: Vec<Known>) -> Vec<Known> {
    let mut seen = HashSet::new();
    let mut known: Vec<Known> = values
        .into_iter()
        .filter_map(|known| {
            let value = known.value.trim_matches(php_trim_char).to_owned();
            let skipped = value.chars().count() < 4 || (!has_letter(&value) && count_numbers(&value) < 6);
            (!skipped && seen.insert((known.kind, value.to_lowercase()))).then_some(Known {
                kind: known.kind,
                value,
            })
        })
        .collect();
    known.sort_by_key(|known| std::cmp::Reverse(known.value.chars().count()));
    known
}

/// Every value People holds that the shield should know: email, phone, WhatsApp and Signal
/// channels, and address line 1, line 2 and postal code. Trashed people are included, since
/// masking too much is safe. Pass the result to [`super::PiiShield::with_known`].
pub async fn known_values() -> laravel::Result<Vec<Known>> {
    let kinds: Vec<String> = KNOWN_CHANNEL_KINDS.iter().map(|(kind, _)| (*kind).to_owned()).collect();
    let channels = PersonChannel::query()
        .filter(PersonChannel::kind.is_in(kinds))
        .get()
        .await?;
    let addresses = PersonAddress::query().get().await?;

    let mut known = Vec::new();
    for channel in channels {
        if let Some((_, kind)) = KNOWN_CHANNEL_KINDS.iter().find(|(name, _)| *name == channel.kind) {
            known.push(Known::new(*kind, channel.value));
        }
    }
    for address in addresses {
        for value in [address.line1, address.line2, address.postal_code]
            .into_iter()
            .flatten()
        {
            known.push(Known::new(Kind::Addr, value));
        }
    }

    Ok(known)
}
