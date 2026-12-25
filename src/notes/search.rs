//! Hybrid search: Postgres full text and embedding similarity, each scaled to 0..1 over its own
//! results, then blended. ALPHA weighs the words; the rest goes to meaning.

use laravel::ai;
use laravel::db;
use laravel::time::ToSpan;

use crate::models::{Note, NotePacket};

pub const ALPHA: f64 = 0.4;

/// A prefix-matching OR query from the owner's words, with anything but letters and digits dropped.
pub fn ts_query(query: &str) -> Option<String> {
    let terms: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .take(12)
        .map(|term| format!("{}:*", term.to_lowercase()))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" | "))
}

/// A vector literal pgvector reads, such as `[0.1,0.2]`.
fn literal(vector: &[f32]) -> String {
    let parts: Vec<String> = vector.iter().map(|value| value.to_string()).collect();
    format!("[{}]", parts.join(","))
}

async fn query_vector(query: &str) -> Option<String> {
    match ai::embed(query)
        .for_query()
        .dimensions(super::EMBED_DIM)
        .cache_for(10.minutes())
        .await
    {
        Ok(response) if response.embedding.dimensions() == super::EMBED_DIM as usize => {
            Some(literal(&response.embedding))
        }
        Ok(_) => None,
        Err(error) => {
            tracing::warn!(%error, "search runs on words alone: couldn't embed the query");
            None
        }
    }
}

/// Ready, untrashed notes matching the query, best first. `kind` narrows to one kind.
pub async fn notes(query: &str, kind: Option<&str>, limit: u64) -> laravel::Result<Vec<Note>> {
    let words = ts_query(query).unwrap_or_else(|| "''".to_owned());
    let kind = kind.unwrap_or_default().to_owned();
    let pool = (limit * 4).max(80) as i64;
    let limit = limit as i64;
    let alpha = ALPHA;
    let rows = match query_vector(query).await {
        Some(vector) => db::query!(
            "WITH kw AS (
                SELECT id, ts_rank_cd(search, to_tsquery('simple', {words})) AS s FROM notes
                WHERE deleted_at IS NULL AND status = 'ready' AND ({kind} = '' OR kind = {kind})
                  AND search @@ to_tsquery('simple', {words})
                ORDER BY s DESC LIMIT {pool}
            ), sem AS (
                SELECT id, 1 - (embedding <=> {vector}::vector) AS s FROM notes
                WHERE deleted_at IS NULL AND status = 'ready' AND ({kind} = '' OR kind = {kind}) AND embedding IS NOT NULL
                ORDER BY embedding <=> {vector}::vector LIMIT {pool}
            ), kwn AS (
                SELECT id, CASE WHEN max(s) OVER () = min(s) OVER () THEN 1.0
                    ELSE (s - min(s) OVER ()) / (max(s) OVER () - min(s) OVER ()) END AS n FROM kw
            ), semn AS (
                SELECT id, CASE WHEN max(s) OVER () = min(s) OVER () THEN 1.0
                    ELSE (s - min(s) OVER ()) / (max(s) OVER () - min(s) OVER ()) END AS n FROM sem
            ), ids AS (SELECT id FROM kw UNION SELECT id FROM sem)
            SELECT ids.id, ({alpha} * coalesce(kwn.n, 0) + (1 - {alpha}) * coalesce(semn.n, 0))::float8 AS score
            FROM ids LEFT JOIN kwn ON kwn.id = ids.id LEFT JOIN semn ON semn.id = ids.id
            ORDER BY score DESC, ids.id DESC LIMIT {limit}"
        )
        .select()
        .await?,
        None => db::query!(
            "SELECT id, ts_rank_cd(search, to_tsquery('simple', {words}))::float8 AS score FROM notes
             WHERE deleted_at IS NULL AND status = 'ready' AND ({kind} = '' OR kind = {kind})
               AND search @@ to_tsquery('simple', {words})
             ORDER BY score DESC, id DESC LIMIT {limit}"
        )
        .select()
        .await?,
    };
    let mut ids = Vec::new();
    for row in rows {
        let id: i64 = row.try_get("id")?;
        ids.push(id as u64);
    }
    let mut found = Note::query().filter(Note::id.is_in(ids.clone())).get().await?;
    found.sort_by_key(|note| ids.iter().position(|id| *id == note.id));
    Ok(found)
}

/// Untrashed packets matching the query by their words, best first.
pub async fn packets(query: &str, limit: u64) -> laravel::Result<Vec<NotePacket>> {
    let Some(words) = ts_query(query) else {
        return Ok(Vec::new());
    };
    let limit = limit as i64;
    let rows = db::query!(
        "SELECT id FROM note_packets WHERE deleted_at IS NULL AND search @@ to_tsquery('simple', {words})
         ORDER BY ts_rank_cd(search, to_tsquery('simple', {words})) DESC, id DESC LIMIT {limit}"
    )
    .select()
    .await?;
    let mut ids = Vec::new();
    for row in rows {
        let id: i64 = row.try_get("id")?;
        ids.push(id as u64);
    }
    let mut found = NotePacket::query()
        .filter(NotePacket::id.is_in(ids.clone()))
        .get()
        .await?;
    found.sort_by_key(|packet| ids.iter().position(|id| *id == packet.id));
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::ts_query;

    #[test]
    fn queries_become_prefix_terms() {
        assert_eq!(ts_query("Green tea!").as_deref(), Some("green:* | tea:*"));
        assert_eq!(ts_query("café & (x)").as_deref(), Some("café:* | x:*"));
        assert_eq!(ts_query(" :* ''"), None);
    }
}
