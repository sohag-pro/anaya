use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Public,
    Private,
    Internal,
}

impl Visibility {
    pub fn parse(value: &str) -> Option<Visibility> {
        match value.to_ascii_lowercase().as_str() {
            "public" => Some(Visibility::Public),
            "private" => Some(Visibility::Private),
            "internal" => Some(Visibility::Internal),
            _ => None,
        }
    }
}

/// How much Anaya says in issue comments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum IssueComments {
    /// A comment at each milestone of a campaign.
    Milestones,
    /// Only the start and the end.
    Minimal,
    Off,
}

/// Whether shell commands in a checkout run on their own or wait for approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CliTrust {
    Auto,
    Approval,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RepoSource {
    /// Found by a sync with GitHub.
    Github,
    /// Added by hand.
    Manual,
}

#[model]
pub struct Repository {
    pub id: u64,
    pub owner: String,
    pub name: String,
    pub description: Option<String>,
    pub default_branch: String,
    pub visibility: Option<Visibility>,
    pub clone_url: Option<String>,
    pub archived: bool,
    pub disabled: bool,
    pub can_push: bool,
    pub enabled: bool,
    pub auto_review: bool,
    pub local_path: Option<String>,
    pub issue_comments: Option<IssueComments>,
    pub cli_trust: Option<CliTrust>,
    pub source: RepoSource,
    pub pushed_at: Option<Timestamp>,
    pub synced_at: Option<Timestamp>,
    /// Whether Security can read the Dependabot alerts, from the last scan.
    pub security_coverage: Option<crate::github::Coverage>,
    pub security_scanned_at: Option<Timestamp>,
    /// Failed Security scans in a row.
    #[default]
    pub security_error_count: i32,
    pub security_error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Repository {
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    pub fn command_trust(&self) -> CliTrust {
        command_trust(self.visibility, self.cli_trust)
    }

    pub fn issue_comment_mode(&self) -> IssueComments {
        issue_comment_mode(self.visibility, self.issue_comments)
    }

    /// Whether Reviews and Campaigns may work on it now.
    pub fn is_usable(&self) -> bool {
        self.enabled && self.can_push && !self.archived && !self.disabled
    }
}

/// Private and internal repositories are trusted; public or unknown ones fail closed.
fn is_closed(visibility: Option<Visibility>) -> bool {
    matches!(visibility, Some(Visibility::Private | Visibility::Internal))
}

/// The owner's choice, else `auto` for private and internal repositories and `approval` for
/// public or unknown ones.
pub fn command_trust(visibility: Option<Visibility>, chosen: Option<CliTrust>) -> CliTrust {
    chosen.unwrap_or(if is_closed(visibility) {
        CliTrust::Auto
    } else {
        CliTrust::Approval
    })
}

/// The owner's choice, else `milestones` for private and internal repositories and `minimal`
/// for public or unknown ones.
pub fn issue_comment_mode(visibility: Option<Visibility>, chosen: Option<IssueComments>) -> IssueComments {
    chosen.unwrap_or(if is_closed(visibility) {
        IssueComments::Milestones
    } else {
        IssueComments::Minimal
    })
}

/// Something a campaign learned about a repository.
#[model]
pub struct RepoLesson {
    pub id: u64,
    pub repository_id: u64,
    pub text: String,
    pub source: String,
    #[default]
    pub hits: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trust_follows_visibility_and_fails_closed() {
        assert_eq!(command_trust(Some(Visibility::Private), None), CliTrust::Auto);
        assert_eq!(command_trust(Some(Visibility::Internal), None), CliTrust::Auto);
        assert_eq!(command_trust(Some(Visibility::Public), None), CliTrust::Approval);
        assert_eq!(command_trust(None, None), CliTrust::Approval);
        assert_eq!(
            command_trust(Some(Visibility::Private), Some(CliTrust::Off)),
            CliTrust::Off
        );
    }

    #[test]
    fn issue_comments_follow_visibility() {
        assert_eq!(
            issue_comment_mode(Some(Visibility::Private), None),
            IssueComments::Milestones
        );
        assert_eq!(
            issue_comment_mode(Some(Visibility::Public), None),
            IssueComments::Minimal
        );
        assert_eq!(issue_comment_mode(None, None), IssueComments::Minimal);
        assert_eq!(
            issue_comment_mode(Some(Visibility::Private), Some(IssueComments::Off)),
            IssueComments::Off
        );
    }
}
