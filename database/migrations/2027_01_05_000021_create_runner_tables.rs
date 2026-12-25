use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // One build environment per repository and owner on the runner host: a compose project
    // with an `app` container and its services, built from the repository's `.anaya/` recipe.
    tx.schema()
        .create("runner_environments", |table| {
            table.id();
            table.foreign_id("repository_id").references("repositories").cascade_on_delete();
            // The campaign that owns it. Null for an environment armed by hand.
            table.big_integer("campaign_id").nullable();
            table.string("repo_key").length(40);
            // The compose project and network: anaya-{scope}-{key}.
            table.string("project").length(80);
            // none, queued, provisioning, ready, repairing, stopped, destroyed or failed.
            table.string("state").length(16).default("none");
            table.string("env_hash").length(64).nullable();
            table.jsonb("recipe").nullable();
            table.jsonb("previous_recipe").nullable();
            table.string("image").length(120).nullable();
            table.jsonb("slots").nullable();
            // The local folder synced into the main slot when it is built.
            table.text("checkout").nullable();
            table.text("last_error").nullable();
            table.integer("repair_attempts").default(0);
            // Bumped on every state change; writes compare it.
            table.big_integer("state_version").default(0);
            table.timestamp("started_at").nullable();
            table.timestamp("stopped_at").nullable();
            table.timestamp("last_exec_at").nullable();
            table.timestamps();
            table.unique(["project"]);
            table.index(["state"]);
        })
        .await?;

    // Every command run in an environment, newest first on the screens.
    tx.schema()
        .create("runner_runs", |table| {
            table.id();
            table
                .foreign_id("environment_id")
                .references("runner_environments")
                .cascade_on_delete();
            table.foreign_id("repository_id").references("repositories").cascade_on_delete();
            table.string("slot").length(40);
            table.text("command");
            table.string("purpose").length(80);
            // running, passed, failed or error.
            table.string("outcome").length(10);
            table.integer("exit_code").nullable();
            table.big_integer("duration_ms").nullable();
            table.text("output_tail").nullable();
            table.text("error").nullable();
            table.timestamp("finished_at").nullable();
            table.timestamps();
            table.index(["environment_id", "created_at"]);
            table.index(["created_at"]);
        })
        .await?;
    Ok(())
}
