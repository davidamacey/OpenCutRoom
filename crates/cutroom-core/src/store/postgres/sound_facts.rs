//! `sound_analyses` and `sound_moments` in `PostgreSQL`.

use tokio_postgres::types::ToSql;
use uuid::Uuid;

use super::Db;
use crate::Result;
use crate::postgres::{GenericClient, Params, Row, execute, row, rows};
use crate::store::sound_facts::{ListedMoment, MomentFilter, SoundMoment, StoredAnalysis};

/// Locks the media item's row until the transaction ends, so its moments are replaced by one save at a time.
const UPSERT_ANALYSIS: &str = "INSERT INTO sound_analyses (project, media_id, file_key, engine_key, facts, created_at) \
     VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (project, media_id) \
     DO UPDATE SET file_key = excluded.file_key, engine_key = excluded.engine_key, facts = excluded.facts, \
         created_at = excluded.created_at RETURNING id";
const DELETE_MOMENTS: &str = "DELETE FROM sound_moments WHERE analysis_id = $1";
/// In the order given, which is the order they are read back in.
const INSERT_MOMENTS: &str = "INSERT INTO sound_moments \
         (public_id, analysis_id, project, media_id, kind, label, start_s, end_s, score) \
     SELECT public_id, $1::bigint, $2::text, $3::text, kind, label, start_s, end_s, score \
     FROM unnest($4::uuid[], $5::text[], $6::text[], $7::float8[], $8::float8[], $9::float8[]) \
         WITH ORDINALITY AS given (public_id, kind, label, start_s, end_s, score, n) ORDER BY n";
const SET_FACTS: &str = "UPDATE sound_analyses SET facts = $3 WHERE project = $1 AND media_id = $2 RETURNING id";
const OF_MEDIA: &str = "SELECT project, media_id, file_key, engine_key, facts FROM sound_analyses \
     WHERE project = $1 AND media_id = ANY($2)";
const BY_FILE: &str = "SELECT project, media_id, file_key, engine_key, facts, id FROM sound_analyses \
     WHERE file_key = $1 AND engine_key = $2 LIMIT 1";
const OF_ONE: &str = "SELECT project, media_id, file_key, engine_key, facts, id FROM sound_analyses \
     WHERE project = $1 AND media_id = $2";
const MOMENTS_OF_ANALYSIS: &str =
    "SELECT kind, label, start_s, end_s, score FROM sound_moments WHERE analysis_id = $1 ORDER BY id";
const CURSOR: &str = "SELECT score, id FROM sound_moments WHERE public_id = $1 AND project = $2";
/// Keyset over `(score, id)`, the order of the index; the filters are checked on the way along it.
/// The page's statement, with a condition only for each filter that is given. A condition such as
/// `$5 IS NULL OR kind = $5` hides from the planner how many rows are left, and a plan made without the values then
/// sorts the moments instead of reading them in order.
fn page_sql(media: bool, kind: bool) -> String {
    let mut sql = String::from(
        "SELECT kind, label, start_s, end_s, score, public_id, media_id FROM sound_moments \
         WHERE project = $1 AND (score, id) < ($2, $3) AND ($4 OR kind <> 'emotion')",
    );
    if media {
        sql.push_str(" AND media_id = ANY($6)");
    }
    // The values follow in this order, so the kind's place depends on whether files were chosen.
    if kind {
        sql.push_str(if media { " AND kind = $7" } else { " AND kind = $6" });
    }
    sql.push_str(" ORDER BY score DESC, id DESC LIMIT $5");
    sql
}

/// The first five columns of an analysis.
fn analysis(row: &Row) -> Result<StoredAnalysis> {
    Ok(StoredAnalysis {
        project: row.try_get(0)?,
        media_id: row.try_get(1)?,
        file_key: row.try_get(2)?,
        engine_key: row.try_get(3)?,
        facts: row.try_get(4)?,
    })
}

/// The first five columns of a moment.
fn moment(row: &Row) -> Result<SoundMoment> {
    Ok(SoundMoment {
        kind: row.try_get(0)?,
        label: row.try_get(1)?,
        start_s: row.try_get(2)?,
        end_s: row.try_get(3)?,
        score: row.try_get(4)?,
    })
}

fn listed(row: &Row) -> Result<ListedMoment> {
    Ok(ListedMoment { id: row.try_get::<_, Uuid>(5)?.to_string(), media_id: row.try_get(6)?, moment: moment(row)? })
}

async fn insert_moments(
    on: &impl GenericClient,
    analysis: i64,
    project: &str,
    media: &str,
    moments: &[SoundMoment],
) -> Result<()> {
    let ids: Vec<_> = moments.iter().map(|_| Uuid::new_v4()).collect();
    let (kinds, labels): (Vec<_>, Vec<_>) = moments.iter().map(|m| (m.kind.as_str(), m.label.as_str())).unzip();
    let seconds = |of: fn(&SoundMoment) -> f64| moments.iter().map(of).collect::<Vec<_>>();
    let (starts, ends, scores) = (seconds(|m| m.start_s), seconds(|m| m.end_s), seconds(|m| m.score));
    let values: Params<'_> = &[&analysis, &project, &media, &ids, &kinds, &labels, &starts, &ends, &scores];
    execute(on, INSERT_MOMENTS, values).await?;
    Ok(())
}

impl Db {
    /// An analysis and its moments, from one moment in time: a save between the two statements would mix them.
    async fn with_moments(&self, sql: &str, values: Params<'_>) -> Result<Option<(StoredAnalysis, Vec<SoundMoment>)>> {
        let mut client = self.client().await?;
        let reading = client.build_transaction().isolation_level(tokio_postgres::IsolationLevel::RepeatableRead);
        let tx = reading.read_only(true).start().await?;
        let Some(found) = row(&tx, sql, values).await? else { return Ok(None) };
        let moments = rows(&tx, MOMENTS_OF_ANALYSIS, &[&found.try_get::<_, i64>(5)?]).await?;
        tx.commit().await?;
        Ok(Some((analysis(&found)?, moments.iter().map(moment).collect::<Result<_>>()?)))
    }

    /// Keeps an analysis and its moments in place of the media item's own before.
    pub(in crate::store) async fn save_sound(
        &self,
        analysis: StoredAnalysis,
        moments: Vec<SoundMoment>,
        now: i64,
    ) -> Result<()> {
        let StoredAnalysis { project, media_id, file_key, engine_key, facts } = &analysis;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        let upsert = tx.prepare_cached(UPSERT_ANALYSIS).await?;
        let id: i64 =
            tx.query_one(&upsert, &[project, media_id, file_key, engine_key, facts, &now]).await?.try_get(0)?;
        execute(&tx, DELETE_MOMENTS, &[&id]).await?;
        insert_moments(&tx, id, project, media_id, &moments).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Adds moments and replaces the facts; false when the media item has no analysis.
    pub(in crate::store) async fn add_sound_moments(
        &self,
        project: String,
        media_id: String,
        facts: String,
        moments: Vec<SoundMoment>,
    ) -> Result<bool> {
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        let Some(found) = row(&tx, SET_FACTS, &[&project, &media_id, &facts]).await? else { return Ok(false) };
        insert_moments(&tx, found.try_get(0)?, &project, &media_id, &moments).await?;
        tx.commit().await?;
        Ok(true)
    }

    pub(in crate::store) async fn sound_analyses(
        &self,
        project: String,
        ids: &[String],
    ) -> Result<Vec<StoredAnalysis>> {
        self.rows(OF_MEDIA, &[&project, &ids]).await?.iter().map(analysis).collect()
    }

    pub(in crate::store) async fn sound_of_file(
        &self,
        file_key: String,
        engine_key: String,
    ) -> Result<Option<(StoredAnalysis, Vec<SoundMoment>)>> {
        self.with_moments(BY_FILE, &[&file_key, &engine_key]).await
    }

    pub(in crate::store) async fn sound_of_media(
        &self,
        project: String,
        media_id: String,
    ) -> Result<Option<(StoredAnalysis, Vec<SoundMoment>)>> {
        self.with_moments(OF_ONE, &[&project, &media_id]).await
    }

    /// Up to `fetch` moments after the moment `after`, best first; `None` when the project has no such moment.
    pub(in crate::store) async fn sound_moments(
        &self,
        project: String,
        filter: MomentFilter,
        after: Option<Uuid>,
        fetch: i64,
    ) -> Result<Option<Vec<ListedMoment>>> {
        let client = self.client().await?;
        let (score, id): (f64, i64) = match after {
            Some(cursor) => match row(&client, CURSOR, &[&cursor, &project]).await? {
                Some(found) => (found.try_get(0)?, found.try_get(1)?),
                None => return Ok(None),
            },
            None => (f64::MAX, i64::MAX),
        };
        let MomentFilter { media_ids, kind, emotion } = filter;
        let media = (!media_ids.is_empty()).then_some(media_ids);
        let sql = page_sql(media.is_some(), kind.is_some());
        let mut values: Vec<&(dyn ToSql + Sync)> = vec![&project, &score, &id, &emotion, &fetch];
        if let Some(media) = &media {
            values.push(media);
        }
        if let Some(kind) = &kind {
            values.push(kind);
        }
        let page = rows(&client, &sql, &values).await?;
        page.iter().map(listed).collect::<Result<_>>().map(Some)
    }
}

#[cfg(all(test, feature = "postgres-tests"))]
mod tests {
    use super::*;
    use crate::store::postgres::tests::plan;

    #[tokio::test]
    async fn sound_queries_use_their_indexes_and_the_page_does_not_sort() {
        plan(UPSERT_ANALYSIS).await.conflicts_on("sound_analyses_project_media_id_key");
        for (sql, index) in [
            (SET_FACTS, "sound_analyses_project_media_id_key"),
            (OF_MEDIA, "sound_analyses_project_media_id_key"),
            (OF_ONE, "sound_analyses_project_media_id_key"),
            (BY_FILE, "sound_analyses_file"),
            (MOMENTS_OF_ANALYSIS, "sound_moments_analysis"),
            (DELETE_MOMENTS, "sound_moments_analysis"),
            (CURSOR, "sound_moments_public_id_key"),
        ] {
            plan(sql).await.uses(&[index]);
        }
        for kind in [false, true] {
            plan(&page_sql(false, kind)).await.uses_unsorted(&["sound_moments_project"]);
            // Chosen files leave few moments: reading them by the index and sorting them costs about the same.
            plan(&page_sql(true, kind)).await.uses(&["sound_moments_project"]);
        }
    }
}
