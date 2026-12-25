use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One review of one pull request at one head commit.
    tx.schema()
        .create("reviews", |table| {
            table.id();
            table.foreign_id("repository_id").nullable().references("repositories").null_on_delete();
            table.foreign_id("user_id").nullable().references("users").null_on_delete();
            // owner/name, kept so the row reads even after the repository is removed.
            table.string("repo").length(255);
            table.integer("number");
            table.string("url").length(500);
            table.string("title").length(500).default("");
            table.string("author").length(100).nullable();
            table.string("base_ref").length(255).default("");
            table.string("head_ref").length(255).default("");
            table.string("head_sha").length(64).nullable();
            table.integer("additions").default(0);
            table.integer("deletions").default(0);
            table.integer("changed_files").default(0);
            // queued, fetching, awaiting_approval, waiting, triaging, reviewing, summarizing, ready,
            // posting, posted, failed, aborted or discarded.
            table.string("status").length(24).default("queued");
            // manual, or auto for the watcher.
            table.string("source").length(10).default("manual");
            // The pull request as the specialists read it.
            table.jsonb("context").nullable();
            // What triage said: summary, picks and reasons.
            table.jsonb("triage").nullable();
            table.text("summary").nullable();
            table.text("error").nullable();
            // Each status change with its time and a note.
            table.jsonb("timeline").nullable();
            table.big_integer("posted_review_id").nullable();
            table.string("posted_url").length(500).nullable();
            table.timestamp("approved_at").nullable();
            table.timestamp("posted_at").nullable();
            // When Claude's plan window frees up, while the review waits on it.
            table.timestamp("held_until").nullable();
            table.timestamps();
            table.index(["status"]);
            table.index(["repo", "number"]);
        })
        .await?;

    // One agent's part in a review, with what it cost.
    tx.schema()
        .create("review_runs", |table| {
            table.id();
            table.foreign_id("review_id").references("reviews").cascade_on_delete();
            table.string("specialist").length(64);
            // triage, specialist or summary.
            table.string("kind").length(16).default("specialist");
            // queued, running, held, succeeded, partial, failed, skipped or aborted.
            table.string("status").length(16).default("queued");
            table.string("model").length(100).nullable();
            table.foreign_id("prompt_version_id").nullable().references("prompt_versions").null_on_delete();
            table.integer("shard_count").default(1);
            table.integer("shards_done").default(0);
            table.integer("shards_failed").default(0);
            table.integer("attempts").default(0);
            table.big_integer("input_tokens").default(0);
            table.big_integer("output_tokens").default(0);
            table.big_integer("cache_read_tokens").default(0);
            table.double("cost_usd").default(0.0);
            table.integer("finding_count").default(0);
            table.text("error").nullable();
            table.text("raw_response").nullable();
            table.timestamp("started_at").nullable();
            table.timestamp("finished_at").nullable();
            table.timestamps();
            table.unique(["review_id", "specialist"]);
        })
        .await?;

    // What the specialists found, merged across specialists and shards.
    tx.schema()
        .create("review_findings", |table| {
            table.id();
            table.foreign_id("review_id").references("reviews").cascade_on_delete();
            table.jsonb("specialists");
            // critical, high, medium, low or info.
            table.string("severity").length(10);
            table.string("file").length(500);
            table.integer("line_start").nullable();
            table.integer("line_end").nullable();
            table.string("title").length(300);
            table.text("message");
            // high, medium or low.
            table.string("confidence").length(10).default("medium");
            table.string("dedup_hash").length(64);
            // Whether the posted comment lists it in its body.
            table.boolean("included").default(true);
            // Whether it asks for changes. Posted inline when its line is in the diff.
            table.boolean("nogo").default(false);
            // The owner flipped it, so no automatic pass changes it again.
            table.boolean("touched").default(false);
            table.timestamps();
            table.index(["review_id", "dedup_hash"]);
            table.index(["review_id", "severity"]);
        })
        .await?;
    Ok(())
}
