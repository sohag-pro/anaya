use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Inboxes Anaya reads over IMAP with an app password. One owner, so no user column.
    tx.schema()
        .create("mail_accounts", |table| {
            table.id();
            table.string("email").length(255).unique();
            // gmail or imap.
            table.string("provider").length(10).default("gmail");
            table.string("imap_host").length(255);
            table.integer("imap_port").default(993);
            // ssl, starttls or none.
            table.string("imap_encryption").length(10).default("ssl");
            table.boolean("validate_cert").default(true);
            // Encrypted with the app key.
            table.text("app_password");
            table.boolean("enabled").default(true);
            table.integer("poll_seconds").default(30);
            // The inbox's UIDVALIDITY and the highest UID read under it.
            table.big_integer("uid_validity").nullable();
            table.big_integer("last_uid").nullable();
            table.timestamp("last_checked_at").nullable();
            table.string("last_error").length(500).nullable();
            table.timestamps();
        })
        .await?;

    // Mail read from those inboxes, gated and summarised. Deleted after 30 days.
    tx.schema()
        .create("mail_messages", |table| {
            table.id();
            table.foreign_id("mail_account_id").references("mail_accounts").cascade_on_delete();
            table.big_integer("uid");
            table.string("message_id").length(191);
            table.string("from_email").length(255).nullable();
            table.string("from_name").length(255).nullable();
            table.string("subject").length(500).nullable();
            table.timestamp("received_at");
            // The cleaned text body, up to 6,000 characters.
            table.text("body_excerpt").nullable();
            table.boolean("bulk").default(false);
            table.foreign_id("person_id").nullable().references("people").null_on_delete();
            // Why the rules skipped it, such as "muted sender".
            table.string("rule").length(120).nullable();
            // now, digest or ignore.
            table.string("verdict").length(10).nullable();
            // rule, model or fallback.
            table.string("verdict_source").length(10).nullable();
            table.double("confidence").nullable();
            table.text("summary").nullable();
            // pending, sent, digested or skipped.
            table.string("delivery").length(10).default("pending");
            table.timestamp("delivered_at").nullable();
            table.foreign_id("expense_id").nullable().references("expenses").null_on_delete();
            table.foreign_id("task_id").nullable().references("tasks").null_on_delete();
            // What the owner did with it, oldest first.
            table.jsonb("actions").nullable();
            table.timestamps();
            table.unique(["mail_account_id", "message_id"]);
            table.index(["delivery", "verdict"]);
            table.index(["received_at"]);
        })
        .await?;

    // Senders to mute or always surface: an address or an @domain.
    tx.schema()
        .create("mail_rules", |table| {
            table.id();
            // mute or vip.
            table.string("kind").length(10);
            table.string("pattern").length(255);
            table.timestamps();
            table.unique(["kind", "pattern"]);
        })
        .await?;
    Ok(())
}
