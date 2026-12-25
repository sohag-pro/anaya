use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Every GitHub repository Anaya works on: the GitHub facts from the last sync, and the local
    // checkout and behaviour the owner set. Reviews and Campaigns read it.
    tx.schema()
        .create("repositories", |table| {
            table.id();
            table.string("owner").length(100);
            table.string("name").length(150);
            table.text("description").nullable();
            table.string("default_branch").length(255).default("main");
            // public, private or internal. Null until GitHub says.
            table.string("visibility").length(16).nullable();
            table.string("clone_url").length(500).nullable();
            table.boolean("archived").default(false);
            // GitHub disabled it, for example for a billing problem.
            table.boolean("disabled").default(false);
            table.boolean("can_push").default(true);
            // Whether Reviews and Campaigns may use it at all.
            table.boolean("enabled").default(true);
            // Whether new pull requests are picked up for review on their own.
            table.boolean("auto_review").default(false);
            table.string("local_path").length(1024).nullable();
            // milestones, minimal or off. Null follows the visibility.
            table.string("issue_comments").length(16).nullable();
            // auto, approval or off. Null follows the visibility.
            table.string("cli_trust").length(16).nullable();
            // github when a sync found it, manual when the owner added it.
            table.string("source").length(10).default("github");
            table.timestamp("pushed_at").nullable();
            table.timestamp("synced_at").nullable();
            table.timestamps();
            table.unique(["owner", "name"]);
            table.index(["enabled"]);
        })
        .await?;

    // What earlier campaigns learned about a repository, fed to the next campaign on it.
    tx.schema()
        .create("repo_lessons", |table| {
            table.id();
            table.foreign_id("repository_id").references("repositories").cascade_on_delete();
            table.string("text").length(200);
            table.string("source").length(64);
            table.integer("hits").default(1);
            table.timestamps();
            table.index(["repository_id", "hits"]);
        })
        .await?;
    Ok(())
}
