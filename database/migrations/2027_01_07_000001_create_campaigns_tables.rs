use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One GitHub issue on its way to one umbrella pull request.
    tx.schema()
        .create("campaigns", |table| {
            table.id();
            table.foreign_id("repository_id").references("repositories").cascade_on_delete();
            table.foreign_id("user_id").nullable().references("users").null_on_delete();
            // owner, or issue_watch for a proposal the issue watcher made.
            table.string("source").length(16).default("owner");
            table.string("issue_url").length(500);
            table.integer("issue_number");
            table.string("issue_title").length(500).default("");
            table.text("issue_body").nullable();
            table.jsonb("issue_labels").nullable();
            table.string("base_branch").length(200);
            table.string("feature_branch").length(200);
            // See CampaignStatus for the list.
            table.string("status").length(32).default("awaiting_approval");
            // Where a paused campaign returns to.
            table.string("paused_from").length(32).nullable();
            table.integer("calls_cap").default(50);
            table.integer("calls_used").default(0);
            table.double("forecast_usd").default(0.0);
            // The plan the PM wrote: summary and tasks.
            table.jsonb("plan").nullable();
            table.integer("interview_round").default(0);
            table.integer("plan_review_round").default(0);
            table.string("umbrella_pr_url").length(500).nullable();
            table.integer("umbrella_pr_number").nullable();
            // The review of the umbrella pull request, run by Reviews.
            table.foreign_id("review_id").nullable().references("reviews").null_on_delete();
            table.integer("feedback_rounds").default(0);
            table.timestamp("feedback_checked_at").nullable();
            table.text("last_error").nullable();
            table.foreign_id("reengaged_from_id").nullable().references("campaigns").null_on_delete();
            table.foreign_id("reengaged_as_id").nullable().references("campaigns").null_on_delete();
            // While Claude's plan limit holds the campaign.
            table.timestamp("limit_until").nullable();
            table.boolean("overrun_noticed").default(false);
            table.timestamp("engaged_at").nullable();
            table.timestamp("approved_at").nullable();
            table.timestamp("finished_at").nullable();
            table.timestamp("inbox_dismissed_at").nullable();
            table.timestamps();
            table.index(["status"]);
            table.index(["issue_url"]);
        })
        .await?;

    // One piece of work in a campaign's plan, built in one engineer lane.
    tx.schema()
        .create("campaign_tasks", |table| {
            table.id();
            table.foreign_id("campaign_id").references("campaigns").cascade_on_delete();
            table.integer("number");
            table.string("title").length(300);
            // build, or investigation for a task that only reports what it found.
            table.string("kind").length(16).default("build");
            table.string("stack").length(32).default("app");
            // What, why and how, with the version.
            table.jsonb("brief");
            table.integer("brief_version").default(1);
            // The paths the task may change.
            table.jsonb("scope");
            table.jsonb("depends_on");
            // See TaskStatus for the list.
            table.string("status").length(24).default("queued");
            // Lane runs so far, and the most the task may use.
            table.integer("attempts").default(0);
            table.integer("max_attempts").default(6);
            table.integer("qa_attempts").default(0);
            // What the task's lane runs cost.
            table.double("cost_usd").default(0.0);
            table.string("engineer_branch").length(200).nullable();
            table.integer("engineer_pr_number").nullable();
            table.string("head_sha").length(64).nullable();
            table.string("merge_sha").length(64).nullable();
            // Notes the next lane run gets: answers, guidance, QA reports.
            table.jsonb("annotations").nullable();
            // The last lane result: changed files, the tests and the engineer's summary.
            table.jsonb("result").nullable();
            table.text("last_report").nullable();
            table.text("last_error").nullable();
            // The feedback round that made a fix task.
            table.integer("feedback_round").nullable();
            // The one lock system: whoever holds the token owns the task until the lease ends.
            table.string("owner_token").length(64).nullable();
            table.timestamp("lease_until").nullable();
            table.integer("resumes").default(0);
            table.timestamps();
            table.unique(["campaign_id", "number"]);
            table.index(["status", "lease_until"]);
        })
        .await?;

    // A card is a chat message: what the PM and the team say in a campaign's chat, and the
    // questions and decisions that wait on the owner. The Inbox reads the open ones.
    tx.schema()
        .create("campaign_cards", |table| {
            table.id();
            table.foreign_id("campaign_id").references("campaigns").cascade_on_delete();
            table.foreign_id("task_id").nullable().references("campaign_tasks").null_on_delete();
            // See CardKind for the list.
            table.string("kind").length(32).default("message");
            // owner, pm, lead, engineer, qa, devops or system.
            table.string("author").length(16).default("pm");
            table.text("body");
            // The buttons: id, label, whether it needs text and how much.
            table.jsonb("options").nullable();
            // A recommended answer for questions, with the reason.
            table.text("recommended").nullable();
            // info for a plain message; open, answered or withdrawn for a card.
            table.string("status").length(16).default("info");
            table.text("answer").nullable();
            table.string("answered_with").length(32).nullable();
            table.timestamp("answered_at").nullable();
            table.boolean("pinned").default(false);
            table.boolean("blocking").default(false);
            table.boolean("pushed").default(false);
            table.timestamp("reminded_at").nullable();
            table.jsonb("meta").nullable();
            table.timestamps();
            table.index(["campaign_id", "id"]);
            table.index(["status"]);
        })
        .await?;

    // The campaign's ledger. Append only; the system log and the task pages read it.
    tx.schema()
        .create("campaign_events", |table| {
            table.id();
            table.foreign_id("campaign_id").references("campaigns").cascade_on_delete();
            table.foreign_id("task_id").nullable().references("campaign_tasks").null_on_delete();
            table.string("actor").length(16).default("system");
            // A typed event: its kind, with its fields in data.
            table.string("kind").length(48);
            table.jsonb("data").nullable();
            table.timestamps();
            table.index(["campaign_id", "id"]);
        })
        .await?;

    // Reviewer comments on the umbrella pull request, sorted into fix rounds.
    tx.schema()
        .create("campaign_feedback", |table| {
            table.id();
            table.foreign_id("campaign_id").references("campaigns").cascade_on_delete();
            table.integer("round");
            // review, thread or comment.
            table.string("source").length(16);
            table.string("github_id").length(100);
            table.string("thread_id").length(100).nullable();
            table.string("author").length(100).nullable();
            table.text("body");
            table.string("path").length(500).nullable();
            table.integer("line").nullable();
            table.string("url").length(500).nullable();
            // new, fixing, answered, fixed, skipped or failed.
            table.string("status").length(16).default("new");
            // code, explain or skip.
            table.string("disposition").length(16).nullable();
            table.text("reply").nullable();
            table.foreign_id("task_id").nullable().references("campaign_tasks").null_on_delete();
            table.timestamp("replied_at").nullable();
            table.timestamps();
            table.unique(["campaign_id", "source", "github_id"]);
        })
        .await
}
