use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tasks", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("title").length(500);
            table.text("notes").nullable();
            table.timestamp("due_at").nullable().index();
            table.string("priority").length(2).default("p2");
            table.string("status").length(24).default("todo");
            table.string("source_type").length(20).default("manual");
            table.big_integer("source_id").nullable();
            table.timestamp("completed_at").nullable();
            table.integer("overdue_nags").default(0);
            table.timestamp("last_overdue_nag_at").nullable();
            table.timestamps();
            table.index(["user_id", "status"]);
        })
        .await?;

    tx.schema()
        .create("task_reminders", |table| {
            table.id();
            table.foreign_id("task_id").constrained().cascade_on_delete();
            table.timestamp("fire_at");
            table.string("channel").length(16);
            table.string("status").length(16).default("pending");
            table.timestamp("sent_at").nullable();
            table.text("error").nullable();
            table.timestamps();
            table.index(["status", "fire_at"]);
        })
        .await
}
