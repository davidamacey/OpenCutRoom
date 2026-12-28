//! `sound_analyses` and `sound_moments` in `SQLite`.

use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use super::{Db, id_list};
use crate::Result;
use crate::store::sound_facts::{ListedMoment, MomentFilter, SoundMoment, StoredAnalysis};

const DELETE_ANALYSIS: &str = "DELETE FROM sound_analyses WHERE project = ?1 AND media_id = ?2";
const INSERT_ANALYSIS: &str = "INSERT INTO sound_analyses (project, media_id, file_key, engine_key, \
     facts, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING id";
const INSERT_MOMENT: &str = "INSERT INTO sound_moments (public_id, analysis_id, project, media_id, kind, \
     label, start_s, end_s, score) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";
const SET_FACTS: &str = "UPDATE sound_analyses SET facts = ?3 WHERE project = ?1 AND media_id = ?2 RETURNING id";
const OF_MEDIA: &str = "SELECT project, media_id, file_key, engine_key, facts FROM sound_analyses \
     WHERE project = ?1 AND media_id IN (SELECT value FROM json_each(?2))";
const BY_FILE: &str = "SELECT id, project, media_id, file_key, engine_key, facts FROM sound_analyses \
     WHERE file_key = ?1 AND engine_key = ?2 LIMIT 1";
const OF_ONE: &str = "SELECT id, project, media_id, file_key, engine_key, facts FROM sound_analyses \
     WHERE project = ?1 AND media_id = ?2";
const MOMENTS_OF_ANALYSIS: &str =
    "SELECT kind, label, start_s, end_s, score FROM sound_moments WHERE analysis_id = ?1 ORDER BY id";
const CURSOR: &str = "SELECT score, id FROM sound_moments WHERE public_id = ?1 AND project = ?2";
/// Keyset over `(score, id)`, the order of the index; the filters are checked on the way along it.
const PAGE: &str = "SELECT public_id, media_id, kind, label, start_s, end_s, score FROM sound_moments \
     WHERE project = ?1 AND (score, id) < (?2, ?3) \
       AND (?4 IS NULL OR media_id IN (SELECT value FROM json_each(?4))) \
       AND (?5 IS NULL OR kind = ?5) AND (?6 OR kind <> 'emotion') \
     ORDER BY score DESC, id DESC LIMIT ?7";

fn analysis_at(row: &Row<'_>, first: usize) -> rusqlite::Result<StoredAnalysis> {
    Ok(StoredAnalysis {
        project: row.get(first)?,
        media_id: row.get(first + 1)?,
        file_key: row.get(first + 2)?,
        engine_key: row.get(first + 3)?,
        facts: row.get(first + 4)?,
    })
}

fn moment_at(row: &Row<'_>, first: usize) -> rusqlite::Result<SoundMoment> {
    Ok(SoundMoment {
        kind: row.get(first)?,
        label: row.get(first + 1)?,
        start_s: row.get(first + 2)?,
        end_s: row.get(first + 3)?,
        score: row.get(first + 4)?,
    })
}

fn insert_moments(c: &Connection, id: i64, project: &str, media: &str, moments: &[SoundMoment]) -> Result<()> {
    let mut insert = c.prepare_cached(INSERT_MOMENT)?;
    for m in moments {
        let public = Uuid::new_v4().to_string();
        insert.execute(params![public, id, project, media, m.kind, m.label, m.start_s, m.end_s, m.score])?;
    }
    Ok(())
}

fn with_moments(
    c: &Connection,
    sql: &str,
    values: &[&dyn rusqlite::ToSql],
) -> Result<Option<(StoredAnalysis, Vec<SoundMoment>)>> {
    let found =
        c.prepare_cached(sql)?.query_row(values, |r| Ok((r.get::<_, i64>(0)?, analysis_at(r, 1)?))).optional()?;
    let Some((id, analysis)) = found else { return Ok(None) };
    let moments = c
        .prepare_cached(MOMENTS_OF_ANALYSIS)?
        .query_map(params![id], |r| moment_at(r, 0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Some((analysis, moments)))
}

impl Db {
    /// Keeps an analysis and its moments in place of the media item's own before.
    pub(in crate::store) async fn save_sound(
        &self,
        analysis: StoredAnalysis,
        moments: Vec<SoundMoment>,
        now: i64,
    ) -> Result<()> {
        self.run(move |c| {
            let tx = c.transaction()?;
            let StoredAnalysis { project, media_id, file_key, engine_key, facts } = &analysis;
            // Its moments go with it (ON DELETE CASCADE).
            tx.prepare_cached(DELETE_ANALYSIS)?.execute(params![project, media_id])?;
            let values = params![project, media_id, file_key, engine_key, facts, now];
            let id = tx.prepare_cached(INSERT_ANALYSIS)?.query_row(values, |r| r.get(0))?;
            insert_moments(&tx, id, project, media_id, &moments)?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    /// Adds moments and replaces the facts; false when the media item has no analysis.
    pub(in crate::store) async fn add_sound_moments(
        &self,
        project: String,
        media_id: String,
        facts: String,
        moments: Vec<SoundMoment>,
    ) -> Result<bool> {
        self.run(move |c| {
            let tx = c.transaction()?;
            let values = params![project, media_id, facts];
            let id: Option<i64> = tx.prepare_cached(SET_FACTS)?.query_row(values, |r| r.get(0)).optional()?;
            if let Some(id) = id {
                insert_moments(&tx, id, &project, &media_id, &moments)?;
            }
            tx.commit()?;
            Ok(id.is_some())
        })
        .await
    }

    pub(in crate::store) async fn sound_analyses(
        &self,
        project: String,
        ids: &[String],
    ) -> Result<Vec<StoredAnalysis>> {
        let ids = id_list(ids)?;
        self.run(move |c| {
            Ok(c.prepare_cached(OF_MEDIA)?
                .query_map(params![project, ids], |r| analysis_at(r, 0))?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    pub(in crate::store) async fn sound_of_file(
        &self,
        file_key: String,
        engine_key: String,
    ) -> Result<Option<(StoredAnalysis, Vec<SoundMoment>)>> {
        self.run(move |c| with_moments(c, BY_FILE, params![file_key, engine_key])).await
    }

    pub(in crate::store) async fn sound_of_media(
        &self,
        project: String,
        media_id: String,
    ) -> Result<Option<(StoredAnalysis, Vec<SoundMoment>)>> {
        self.run(move |c| with_moments(c, OF_ONE, params![project, media_id])).await
    }

    /// Up to `fetch` moments after the moment `after`, best first; `None` when the project has no such moment.
    pub(in crate::store) async fn sound_moments(
        &self,
        project: String,
        filter: MomentFilter,
        after: Option<Uuid>,
        fetch: i64,
    ) -> Result<Option<Vec<ListedMoment>>> {
        let media = if filter.media_ids.is_empty() { None } else { Some(id_list(&filter.media_ids)?) };
        self.run(move |c| {
            let start: Option<(f64, i64)> = match after {
                Some(id) => c
                    .prepare_cached(CURSOR)?
                    .query_row(params![id.to_string(), project], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?,
                None => Some((f64::MAX, i64::MAX)),
            };
            let Some((score, id)) = start else { return Ok(None) };
            let values = params![project, score, id, media, filter.kind, filter.emotion, fetch];
            let rows = c
                .prepare_cached(PAGE)?
                .query_map(values, |r| {
                    Ok(ListedMoment { id: r.get(0)?, media_id: r.get(1)?, moment: moment_at(r, 2)? })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Some(rows))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sqlite::{connection, query_plan};

    #[test]
    fn sound_queries_use_their_indexes_and_the_page_does_not_sort() {
        let conn = connection();
        let plan = |sql| query_plan(&conn, sql);
        for (sql, index) in [
            (DELETE_ANALYSIS, "sqlite_autoindex_sound_analyses_1"),
            (SET_FACTS, "sqlite_autoindex_sound_analyses_1"),
            (OF_MEDIA, "sqlite_autoindex_sound_analyses_1"),
            (BY_FILE, "sound_analyses_file"),
            (OF_ONE, "sqlite_autoindex_sound_analyses_1"),
            (MOMENTS_OF_ANALYSIS, "sound_moments_analysis"),
            (CURSOR, "sqlite_autoindex_sound_moments_1"),
            (PAGE, "sound_moments_project"),
        ] {
            let lines = plan(sql);
            assert!(lines.iter().any(|l| l.contains(index)), "{sql}: {lines:?}");
            assert!(!lines.iter().any(|l| l.starts_with("SCAN sound_") || l.contains("TEMP B-TREE")), "{lines:?}");
        }
    }
}
