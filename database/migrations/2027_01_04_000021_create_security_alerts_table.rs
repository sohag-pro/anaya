use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Vulnerable dependencies Dependabot reports for each repository. One row per advisory,
    // package and manifest. `state` is GitHub's view (open, fixed, dismissed); a dismissal made in
    // Anaya sets `dismissed_at` and keeps the state, so the next scan doesn't undo it.
    tx.schema()
        .create("security_alerts", |table| {
            table.id();
            table.foreign_id("repository_id").references("repositories").cascade_on_delete();
            table.integer("number").nullable();
            table.string("canonical_id").length(100);
            table.string("cve_id").length(40).nullable();
            table.string("ghsa_id").length(40).nullable();
            table.string("ecosystem").length(40).default("");
            table.string("package_name").length(200).default("");
            table.string("manifest_path").length(300).default("");
            // runtime, dev, ci or unknown.
            table.string("scope").length(10).default("unknown");
            // critical, high, medium, low or unknown, and its sort rank (critical 5 to low 1).
            table.string("severity").length(10).default("unknown");
            table.small_integer("severity_rank").default(3);
            table.double("cvss").nullable();
            table.string("cvss_vector").length(200).nullable();
            table.double("epss").nullable();
            table.double("epss_percentile").nullable();
            // On the CISA Known Exploited Vulnerabilities list.
            table.boolean("kev").default(false);
            table.timestamp("kev_added_at").nullable();
            table.string("summary").length(500).default("");
            table.text("description").nullable();
            table.string("vulnerable_range").length(200).nullable();
            table.string("fixed_version").length(100).nullable();
            table.string("url").length(500).nullable();
            table.jsonb("references").nullable();
            table.string("state").length(10).default("open");
            table.timestamp("dismissed_at").nullable();
            table.string("dismiss_reason").length(300).nullable();
            table.timestamp("acknowledged_at").nullable();
            table.timestamp("fixed_at").nullable();
            table.timestamp("published_at").nullable();
            table.timestamp("first_seen_at").nullable();
            table.timestamp("last_seen_at").nullable();
            // The highest reason already announced (a push or a digest line), or none.
            table.string("notified_level").length(10).nullable();
            table.timestamp("notified_at").nullable();
            // Waiting for the next digest.
            table.boolean("digest_pending").default(false);
            table.timestamps();
            table.index(["cve_id"]);
            table.index(["repository_id", "state"]);
        })
        .await?;
    // GitHub compares owner, package and advisory ids without case, so the dedupe key does too.
    tx.query(
        "CREATE UNIQUE INDEX security_alerts_identity ON security_alerts \
         (repository_id, lower(canonical_id), lower(package_name), manifest_path)",
    )
    .statement()
    .await?;
    // The board and the badge only ever read live alerts.
    tx.query(
        "CREATE INDEX security_alerts_live ON security_alerts (repository_id, severity_rank) \
         WHERE state = 'open' AND dismissed_at IS NULL",
    )
    .statement()
    .await?;

    // The CISA Known Exploited Vulnerabilities catalog, refreshed daily.
    tx.schema()
        .create("kev_entries", |table| {
            table.id();
            table.string("cve_id").length(40).unique();
            table.timestamp("added_at").nullable();
            table.boolean("known_ransomware").default(false);
            table.string("vendor").length(200).nullable();
            table.string("product").length(200).nullable();
            table.timestamps();
        })
        .await?;
    Ok(())
}
