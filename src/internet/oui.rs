//! MAC address to maker, from the IEEE OUI registry bundled at `resources/data/oui.tsv.gz`:
//! one line per prefix, six hex digits, a tab, then the organization's name.

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

static TABLE: &[u8] = include_bytes!("../../resources/data/oui.tsv.gz");

fn table() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut text = String::new();
        if flate2::read::GzDecoder::new(TABLE).read_to_string(&mut text).is_err() {
            return HashMap::new();
        }
        text.lines()
            .filter_map(|line| {
                let (prefix, name) = line.split_once('\t')?;
                (prefix.len() == 6).then(|| (prefix.to_owned(), name.trim().to_owned()))
            })
            .collect()
    })
}

/// The first three octets of a MAC as six upper-case hex digits.
pub fn prefix(mac: &str) -> Option<String> {
    let hex: String = mac
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<String>()
        .to_uppercase();
    (hex.len() >= 6).then(|| hex[..6].to_owned())
}

/// The maker's name in title case, or `None` for an unknown or randomized address.
pub fn vendor(mac: &str) -> Option<String> {
    let name = table().get(&prefix(mac)?)?;
    Some(tidy(name))
}

const SUFFIXES: [&str; 12] = [
    "inc",
    "inc.",
    "co.",
    "co.,ltd",
    "co.,ltd.",
    "ltd",
    "ltd.",
    "corporation",
    "corp",
    "corp.",
    "llc",
    "limited",
];

fn title(word: &str) -> String {
    word.split('-')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) if part.chars().filter(char::is_ascii_alphabetic).count() > 3 => {
                    first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect()
                }
                _ => part.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// A short maker name: legal suffixes dropped, and the registry's all-caps names in title case.
/// Short words such as "LG" or "HP" stay as they are.
fn tidy(name: &str) -> String {
    let mut words: Vec<&str> = name.split_whitespace().collect();
    while words.len() > 1
        && words
            .last()
            .is_some_and(|word| SUFFIXES.contains(&word.trim_end_matches(',').to_lowercase().as_str()))
    {
        words.pop();
    }
    let shouting = !name.chars().any(char::is_lowercase);
    words
        .iter()
        .map(|word| if shouting { title(word) } else { (*word).to_owned() })
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches([',', '.'])
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_ignore_separators() {
        assert_eq!(prefix("aa:bb:cc:dd:ee:ff").as_deref(), Some("AABBCC"));
        assert_eq!(prefix("AA-BB").as_deref(), None);
    }

    #[test]
    fn known_prefixes_have_a_maker() {
        assert_eq!(vendor("00:00:00:12:34:56").as_deref(), Some("Xerox"));
        assert_eq!(vendor("00:03:93:12:34:56").as_deref(), Some("Apple"));
        assert_eq!(tidy("TP-LINK TECHNOLOGIES CO.,LTD."), "TP-Link Technologies");
        assert_eq!(tidy("Samsung Electronics Co.,Ltd"), "Samsung Electronics");
        assert_eq!(tidy("LG Electronics"), "LG Electronics");
    }
}
