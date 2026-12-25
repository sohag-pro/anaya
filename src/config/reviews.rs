use laravel::config::Section;

/// Reviews: how big a pull request one Claude call may carry and how much of the result is posted.
#[derive(Debug, Clone, Section)]
pub struct Reviews {
    /// Characters of context one specialist call may carry. A bigger pull request is split into
    /// shards of this size.
    #[env("REVIEW_SHARD_BUDGET_CHARS", default = 800000)]
    pub shard_budget_chars: usize,
    /// The most shards one specialist splits a pull request into. Files past it are reported as a
    /// finding instead of being reviewed.
    #[env("REVIEW_MAX_SHARDS", default = 20)]
    pub max_shards: usize,
    /// The most findings the posted comment lists in its body. The rest go to the collapsed report.
    #[env("REVIEW_MAX_FINDINGS", default = 10)]
    pub max_findings: usize,
    /// Seconds one specialist call may run.
    #[env("REVIEW_CALL_TIMEOUT", default = 600)]
    pub call_timeout: u64,
}

impl Reviews {
    pub fn budget(&self) -> crate::reviews::context::Budget {
        crate::reviews::context::Budget {
            chars: self.shard_budget_chars.max(20_000),
            max_shards: self.max_shards.max(1),
        }
    }
}
