use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Critical,
    High,
    Medium,
    Low,
    Unknown,
}

impl Severity {
    pub const ALL: [Severity; 5] = [
        Severity::Critical,
        Severity::High,
        Severity::Medium,
        Severity::Low,
        Severity::Unknown,
    ];

    pub fn parse(value: &str) -> Severity {
        match value.trim().to_ascii_lowercase().as_str() {
            "critical" => Severity::Critical,
            "high" => Severity::High,
            "medium" | "moderate" => Severity::Medium,
            "low" => Severity::Low,
            _ => Severity::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Critical => "critical",
            Severity::High => "high",
            Severity::Medium => "medium",
            Severity::Low => "low",
            Severity::Unknown => "unknown",
        }
    }

    /// The sort rank: critical first, and unknown above medium because it may be anything.
    pub fn rank(self) -> i16 {
        match self {
            Severity::Critical => 5,
            Severity::High => 4,
            Severity::Unknown => 3,
            Severity::Medium => 2,
            Severity::Low => 1,
        }
    }
}

/// GitHub's view of the alert. A dismissal made in Anaya keeps the state and sets `dismissed_at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AlertState {
    Open,
    Fixed,
    Dismissed,
}

/// Where the dependency runs. Development-only dependencies never page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DependencyScope {
    Runtime,
    Dev,
    Ci,
    Unknown,
}

impl DependencyScope {
    pub fn parse(value: &str) -> DependencyScope {
        match value {
            "runtime" => DependencyScope::Runtime,
            "dev" | "development" => DependencyScope::Dev,
            "ci" => DependencyScope::Ci,
            _ => DependencyScope::Unknown,
        }
    }
}

#[model]
pub struct SecurityAlert {
    pub id: u64,
    pub repository_id: u64,
    pub number: Option<i32>,
    pub canonical_id: String,
    pub cve_id: Option<String>,
    pub ghsa_id: Option<String>,
    pub ecosystem: String,
    pub package_name: String,
    pub manifest_path: String,
    pub scope: DependencyScope,
    pub severity: Severity,
    pub severity_rank: i16,
    pub cvss: Option<f64>,
    pub cvss_vector: Option<String>,
    pub epss: Option<f64>,
    pub epss_percentile: Option<f64>,
    #[default]
    pub kev: bool,
    pub kev_added_at: Option<Timestamp>,
    pub summary: String,
    pub description: Option<String>,
    pub vulnerable_range: Option<String>,
    pub fixed_version: Option<String>,
    pub url: Option<String>,
    pub references: Option<Json<Vec<String>>>,
    pub state: AlertState,
    pub dismissed_at: Option<Timestamp>,
    pub dismiss_reason: Option<String>,
    pub acknowledged_at: Option<Timestamp>,
    pub fixed_at: Option<Timestamp>,
    pub published_at: Option<Timestamp>,
    pub first_seen_at: Option<Timestamp>,
    pub last_seen_at: Option<Timestamp>,
    pub notified_level: Option<String>,
    pub notified_at: Option<Timestamp>,
    #[default]
    pub digest_pending: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl SecurityAlert {
    /// Open on GitHub and not dismissed here.
    pub fn is_live(&self) -> bool {
        self.state == AlertState::Open && self.dismissed_at.is_none()
    }
}

/// One entry of the CISA Known Exploited Vulnerabilities catalog.
#[model]
pub struct KevEntry {
    pub id: u64,
    pub cve_id: String,
    pub added_at: Option<Timestamp>,
    #[default]
    pub known_ransomware: bool,
    pub vendor: Option<String>,
    pub product: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
