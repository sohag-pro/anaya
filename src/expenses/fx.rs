//! The latest exchange rate to BDT, fetched on demand and kept for a day per currency. A failed
//! lookup leaves the BDT amount empty so the expense waits for a rate.

use laravel::cache;
use laravel::http::client;
use laravel::time::ToSpan;

fn valid(currency: &str) -> bool {
    currency.len() == 3 && currency.chars().all(|c| c.is_ascii_uppercase())
}

/// One unit of `currency` in BDT, as a decimal string.
pub async fn rate(currency: &str) -> Option<String> {
    if currency == "BDT" {
        return Some("1".into());
    }
    if !valid(currency) {
        return None;
    }
    let key = format!("money:fx:{currency}");
    if let Ok(Some(rate)) = cache::get::<String>(&key).await {
        return Some(rate);
    }
    let config = super::config();
    let url = config.fx_url.replace("{base}", currency);
    let response = client::get(url)
        .accept_json()
        .timeout((config.fx_timeout as i64).seconds())
        .await
        .ok()?;
    if !response.successful() {
        return None;
    }
    let body: serde_json::Value = response.json().ok()?;
    let rate = body["rates"]["BDT"]
        .as_f64()
        .filter(|rate| *rate > 0.0 && rate.is_finite())?;
    let rate = format!("{rate:.6}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned();
    let _ = cache::put(&key, rate.clone(), 24.hours()).await;
    Some(rate)
}
