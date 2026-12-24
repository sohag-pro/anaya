//! App settings: a typed registry of every key, stored as JSON text in `app_settings`.
//!
//! Each setting belongs to one section, has a kind that validates its value, and a default
//! that applies until the owner saves something else. Unknown keys are never read or written.

use laravel::db::{self, col, values};
use laravel::validation::InvalidInput;
use serde_json::{Map, Value};

mod registry;

pub use registry::REGISTRY;

/// How a setting's value is checked before it is saved.
pub enum Kind {
    Bool,
    Choice(&'static [&'static str]),
    Int {
        min: i64,
        max: i64,
    },
    Text {
        max: usize,
    },
    /// An IANA timezone name, such as `Asia/Dhaka`.
    Timezone,
}

pub struct Setting {
    pub key: &'static str,
    pub section: &'static str,
    pub kind: Kind,
    /// The default as a JSON literal, parsed on read.
    pub default: &'static str,
}

impl Setting {
    pub fn default_value(&self) -> Value {
        serde_json::from_str(self.default).expect("setting defaults are valid JSON")
    }

    /// The part of the key after the section, such as `mode` for `appearance.mode`.
    pub fn name(&self) -> &'static str {
        self.key
            .strip_prefix(self.section)
            .and_then(|rest| rest.strip_prefix('.'))
            .unwrap_or(self.key)
    }

    /// Checks a value against the kind, returning the value to store or a message for the form.
    pub fn validate(&self, value: &Value) -> Result<Value, String> {
        match (&self.kind, value) {
            (Kind::Bool, Value::Bool(_)) => Ok(value.clone()),
            (Kind::Bool, _) => Err("Choose on or off.".into()),
            (Kind::Choice(options), Value::String(choice)) if options.contains(&choice.as_str()) => Ok(value.clone()),
            (Kind::Choice(_), _) => Err("Choose one of the options.".into()),
            (Kind::Int { min, max }, Value::Number(number)) => match number.as_i64() {
                Some(n) if (*min..=*max).contains(&n) => Ok(value.clone()),
                _ => Err(format!("Enter a whole number from {min} to {max}.")),
            },
            (Kind::Int { min, max }, _) => Err(format!("Enter a whole number from {min} to {max}.")),
            (Kind::Text { max }, Value::String(text)) => {
                let text = text.trim();
                if text.chars().count() > *max {
                    Err(format!("Keep it to {max} characters or fewer."))
                } else {
                    Ok(Value::String(text.to_owned()))
                }
            }
            (Kind::Text { .. }, _) => Err("Enter some text.".into()),
            (Kind::Timezone, Value::String(name)) if laravel::time::tz::TimeZone::get(name).is_ok() => {
                Ok(value.clone())
            }
            (Kind::Timezone, _) => Err("Choose a timezone from the list.".into()),
        }
    }
}

pub fn find(key: &str) -> Option<&'static Setting> {
    REGISTRY.iter().find(|setting| setting.key == key)
}

pub fn in_section(section: &str) -> impl Iterator<Item = &'static Setting> {
    REGISTRY.iter().filter(move |setting| setting.section == section)
}

pub fn has_section(section: &str) -> bool {
    in_section(section).next().is_some()
}

#[derive(db::FromRow)]
struct Row {
    key: String,
    value: String,
}

/// The section's values keyed by name, with defaults for anything never saved.
pub async fn section(section: &str) -> laravel::Result<Map<String, Value>> {
    let settings: Vec<&Setting> = in_section(section).collect();
    let keys: Vec<&str> = settings.iter().map(|setting| setting.key).collect();
    let rows: Vec<Row> = db::table("app_settings").filter(col("key").is_in(&keys)).get().await?;

    Ok(settings
        .into_iter()
        .map(|setting| {
            let stored = rows
                .iter()
                .find(|row| row.key == setting.key)
                .and_then(|row| serde_json::from_str::<Value>(&row.value).ok())
                .filter(|value| setting.validate(value).is_ok());
            (
                setting.name().to_owned(),
                stored.unwrap_or_else(|| setting.default_value()),
            )
        })
        .collect())
}

/// One setting's value, or its default.
pub async fn get(key: &str) -> laravel::Result<Value> {
    let setting = find(key).ok_or_else(|| laravel::Error::msg(format!("unknown setting {key}")))?;
    let mut values = section(setting.section).await?;
    Ok(values.remove(setting.name()).unwrap_or_else(|| setting.default_value()))
}

pub async fn get_bool(key: &str) -> laravel::Result<bool> {
    Ok(get(key).await?.as_bool().unwrap_or(false))
}

pub async fn get_int(key: &str) -> laravel::Result<i64> {
    Ok(get(key).await?.as_i64().unwrap_or(0))
}

pub async fn get_str(key: &str) -> laravel::Result<String> {
    Ok(get(key).await?.as_str().unwrap_or_default().to_owned())
}

/// The owner's timezone, for dates in notifications and for presets such as "tomorrow at 9".
pub async fn timezone() -> laravel::Result<laravel::time::tz::TimeZone> {
    let name = get_str("general.timezone").await?;
    Ok(laravel::time::tz::TimeZone::get(&name).unwrap_or(laravel::time::tz::TimeZone::UTC))
}

/// Saves an already validated value.
pub async fn put(key: &str, value: &Value, user_id: Option<u64>) -> laravel::Result<()> {
    let now = laravel::now();
    db::table("app_settings")
        .upsert(
            values! {
                key: key,
                value: value.to_string(),
                updated_by: user_id,
                created_at: now.clone(),
                updated_at: now,
            },
            ["key"],
            ["value", "updated_by", "updated_at"],
        )
        .await?;
    Ok(())
}

/// Validates every value a section form sent, keyed by setting name.
/// Returns the values to save, or the error for each field that failed.
pub fn validate_section(
    section: &str,
    input: &Map<String, Value>,
) -> Result<Vec<(&'static Setting, Value)>, InvalidInput> {
    let mut accepted = Vec::new();
    let mut errors = InvalidInput::new();
    for setting in in_section(section) {
        let Some(value) = input.get(setting.name()) else {
            continue;
        };
        match setting.validate(value) {
            Ok(value) => accepted.push((setting, value)),
            Err(message) => {
                errors.add(setting.name(), message);
            }
        }
    }
    if errors.is_empty() { Ok(accepted) } else { Err(errors) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_key_is_unique_and_every_default_is_valid() {
        for (index, setting) in REGISTRY.iter().enumerate() {
            assert!(
                REGISTRY[index + 1..].iter().all(|other| other.key != setting.key),
                "{} is registered twice",
                setting.key
            );
            assert!(
                setting.key.starts_with(&format!("{}.", setting.section)),
                "{}",
                setting.key
            );
            assert!(
                setting.validate(&setting.default_value()).is_ok(),
                "{} default",
                setting.key
            );
        }
    }

    #[test]
    fn kinds_reject_values_of_the_wrong_shape() {
        let choice = Setting {
            key: "s.c",
            section: "s",
            kind: Kind::Choice(&["a", "b"]),
            default: "\"a\"",
        };
        assert!(choice.validate(&json!("b")).is_ok());
        assert!(choice.validate(&json!("z")).is_err());
        assert!(choice.validate(&json!(true)).is_err());

        let int = Setting {
            key: "s.i",
            section: "s",
            kind: Kind::Int { min: 1, max: 10 },
            default: "5",
        };
        assert!(int.validate(&json!(10)).is_ok());
        assert!(int.validate(&json!(11)).is_err());
        assert!(int.validate(&json!(2.5)).is_err());

        let text = Setting {
            key: "s.t",
            section: "s",
            kind: Kind::Text { max: 3 },
            default: "\"\"",
        };
        assert_eq!(text.validate(&json!("  ab ")), Ok(json!("ab")));
        assert!(text.validate(&json!("abcd")).is_err());

        let flag = Setting {
            key: "s.b",
            section: "s",
            kind: Kind::Bool,
            default: "false",
        };
        assert!(flag.validate(&json!("yes")).is_err());
        assert_eq!(flag.name(), "b");
    }
}
