//! The CISA Known Exploited Vulnerabilities catalog. A daily refresh stores it and flags every
//! alert whose CVE is listed. A fresh listing on a live alert pages at once; a delisting is quiet.

use std::collections::{BTreeSet, HashMap};

use laravel::http::client;
use laravel::model::{row, update};
use laravel::time::{Timestamp, ToSpan};
use serde::Deserialize;

use crate::models::{KevEntry, Repository, SecurityAlert};

const CHUNK: usize = 500;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEntry {
    #[serde(rename = "cveID")]
    cve_id: String,
    date_added: Option<String>,
    known_ransomware_campaign_use: Option<String>,
    vendor_project: Option<String>,
    product: Option<String>,
}

#[derive(Deserialize)]
struct RawCatalog {
    vulnerabilities: Vec<RawEntry>,
}

/// One catalog entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub cve_id: String,
    pub added_at: Option<Timestamp>,
    pub known_ransomware: bool,
    pub vendor: Option<String>,
    pub product: Option<String>,
}

fn clip(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().chars().take(200).collect::<String>())
        .filter(|text| !text.is_empty())
}

/// Reads the CISA JSON feed. Entries without a CVE id are skipped.
pub fn parse(text: &str) -> laravel::Result<Vec<Entry>> {
    let raw: RawCatalog = serde_json::from_str(text)?;
    Ok(raw
        .vulnerabilities
        .into_iter()
        .filter(|entry| entry.cve_id.starts_with("CVE-") && entry.cve_id.len() <= 40)
        .map(|entry| Entry {
            cve_id: entry.cve_id.to_uppercase(),
            added_at: entry
                .date_added
                .and_then(|date| format!("{}T00:00:00Z", date.trim()).parse().ok()),
            known_ransomware: entry
                .known_ransomware_campaign_use
                .is_some_and(|value| value.eq_ignore_ascii_case("known")),
            vendor: clip(entry.vendor_project),
            product: clip(entry.product),
        })
        .collect())
}

/// What a refresh did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Refresh {
    pub entries: usize,
    pub listed: usize,
    pub delisted: usize,
}

/// Downloads the catalog, stores it and flags the alerts. A failed download changes nothing.
pub async fn refresh() -> laravel::Result<Option<Refresh>> {
    let url = super::config().kev_url;
    if url.trim().is_empty() {
        return Ok(None);
    }
    let response = client::get(url.trim()).accept_json().timeout(60.seconds()).await?;
    if !response.successful() {
        tracing::warn!(status = %response.status(), "the CISA catalog couldn't be downloaded");
        return Ok(None);
    }
    let entries = parse(&response.text())?;
    store(&entries).await?;
    Ok(Some(flag(&entries).await?))
}

async fn store(entries: &[Entry]) -> laravel::Result<()> {
    for chunk in entries.chunks(CHUNK) {
        let rows = chunk.iter().map(|entry| {
            row!(KevEntry {
                cve_id: entry.cve_id.clone(),
                added_at: entry.added_at,
                known_ransomware: entry.known_ransomware,
                vendor: entry.vendor.clone(),
                product: entry.product.clone(),
            })
        });
        KevEntry::upsert(
            rows,
            [KevEntry::cve_id],
            (
                KevEntry::added_at,
                KevEntry::known_ransomware,
                KevEntry::vendor,
                KevEntry::product,
            ),
        )
        .await?;
    }
    Ok(())
}

/// Sets `kev` on every alert from the catalog, then pages for live alerts that just turned
/// exploited.
pub async fn flag(entries: &[Entry]) -> laravel::Result<Refresh> {
    let listed: HashMap<&str, Option<Timestamp>> = entries
        .iter()
        .map(|entry| (entry.cve_id.as_str(), entry.added_at))
        .collect();
    let mut refresh = Refresh {
        entries: entries.len(),
        ..Refresh::default()
    };
    let mut escalated: BTreeSet<u64> = BTreeSet::new();
    let alerts = SecurityAlert::query()
        .filter(SecurityAlert::cve_id.is_not_null())
        .get()
        .await?;
    for mut alert in alerts {
        let cve = alert.cve_id.clone().unwrap_or_default().to_uppercase();
        match (listed.get(cve.as_str()), alert.kev) {
            (Some(added), false) => {
                let added = *added;
                update!(alert {
                    kev: true,
                    kev_added_at: added
                })
                .await?;
                refresh.listed += 1;
                if alert.is_live() {
                    escalated.insert(alert.repository_id);
                }
            }
            (None, true) => {
                update!(alert {
                    kev: false,
                    kev_added_at: None::<Timestamp>,
                })
                .await?;
                refresh.delisted += 1;
            }
            _ => {}
        }
    }
    for repo_id in escalated {
        if let Some(repo) = Repository::find(repo_id).await? {
            super::notify::after_scan(&repo, false).await?;
        }
    }
    if refresh.listed + refresh.delisted > 0 {
        crate::live::touch(&[super::TOPIC]).await;
    }
    Ok(refresh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feed_reads_each_listing() {
        let text = r#"{"title":"CISA Catalog","vulnerabilities":[
            {"cveID":"CVE-2021-44228","vendorProject":"Example","product":"Logger",
             "dateAdded":"2021-12-10","knownRansomwareCampaignUse":"Known"},
            {"cveID":"cve-2024-0001","dateAdded":"bad","knownRansomwareCampaignUse":"Unknown"},
            {"cveID":"NOT-A-CVE"}]}"#;
        let entries = parse(text).unwrap();
        assert_eq!(entries.len(), 1, "ids must start with CVE- as CISA writes them");
        assert_eq!(entries[0].cve_id, "CVE-2021-44228");
        assert!(entries[0].known_ransomware);
        assert_eq!(entries[0].added_at.unwrap().to_string(), "2021-12-10T00:00:00Z");
        assert_eq!(entries[0].vendor.as_deref(), Some("Example"));
        assert!(parse("{}").is_err());
    }
}
