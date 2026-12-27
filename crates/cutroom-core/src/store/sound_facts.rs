//! What the audio engine found in the recordings of a project: one analysis per media item, with the file and engine
//! it was made from, and its moments (a laugh, a long pause). The same file in another project is analysed once: its
//! analysis is found by the file and copied.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::Value;
use uuid::Uuid;

use super::Store;
use crate::{Error, Page, PageRequest, Result, now_ms};

/// One media item's analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundAnalysis {
    /// The engine project.
    pub project: String,
    /// The engine media id.
    pub media_id: String,
    /// The recording: its file, size, time and track.
    pub file_key: String,
    /// The engine version and models that answered.
    pub engine_key: String,
    /// What was found about the file as a whole.
    pub facts: Value,
}

/// A stretch of a recording worth knowing about.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundMoment {
    /// What kind, such as `laughter`.
    pub kind: String,
    /// The sound, phrase or emotion it names.
    pub label: String,
    /// Seconds of the media.
    pub start_s: f64,
    /// Seconds of the media.
    pub end_s: f64,
    /// 0 to 1, within its kind.
    pub score: f64,
}

/// A moment as a page lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct ListedMoment {
    /// The cursor of the page after it.
    pub id: String,
    /// The media item.
    pub media_id: String,
    /// The moment.
    pub moment: SoundMoment,
}

/// Which moments a page holds.
#[derive(Clone, Debug, Default)]
pub struct MomentFilter {
    /// Only these media items; all when empty.
    pub media_ids: Vec<String>,
    /// Only this kind.
    pub kind: Option<String>,
    /// Emotion moments too.
    pub emotion: bool,
}

pub(crate) const DELETE_ANALYSIS: &str = "DELETE FROM sound_analyses WHERE project = ?1 AND media_id = ?2";
pub(crate) const INSERT_ANALYSIS: &str = "INSERT INTO sound_analyses (project, media_id, file_key, engine_key, \
     facts, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6) RETURNING id";
pub(crate) const INSERT_MOMENT: &str = "INSERT INTO sound_moments (public_id, analysis_id, project, media_id, kind, \
     label, start_s, end_s, score) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";
pub(crate) const SET_FACTS: &str =
    "UPDATE sound_analyses SET facts = ?3 WHERE project = ?1 AND media_id = ?2 RETURNING id";
/// The media ids come as one JSON list, so a page is one statement however long it is.
pub(crate) const OF_MEDIA: &str = "SELECT project, media_id, file_key, engine_key, facts FROM sound_analyses \
     WHERE project = ?1 AND media_id IN (SELECT value FROM json_each(?2))";
pub(crate) const BY_FILE: &str = "SELECT id, project, media_id, file_key, engine_key, facts FROM sound_analyses \
     WHERE file_key = ?1 AND engine_key = ?2 LIMIT 1";
pub(crate) const OF_ONE: &str = "SELECT id, project, media_id, file_key, engine_key, facts FROM sound_analyses \
     WHERE project = ?1 AND media_id = ?2";
pub(crate) const MOMENTS_OF_ANALYSIS: &str =
    "SELECT kind, label, start_s, end_s, score FROM sound_moments WHERE analysis_id = ?1 ORDER BY id";
pub(crate) const CURSOR: &str = "SELECT score, id FROM sound_moments WHERE public_id = ?1 AND project = ?2";
/// Keyset over `(score, id)`, the order of the index; the filters are checked on the way along it.
pub(crate) const PAGE: &str = "SELECT public_id, media_id, kind, label, start_s, end_s, score FROM sound_moments \
     WHERE project = ?1 AND (score, id) < (?2, ?3) \
       AND (?4 IS NULL OR media_id IN (SELECT value FROM json_each(?4))) \
       AND (?5 IS NULL OR kind = ?5) AND (?6 OR kind <> 'emotion') \
     ORDER BY score DESC, id DESC LIMIT ?7";

fn analysis_at(row: &Row<'_>, first: usize) -> rusqlite::Result<(SoundAnalysis, String)> {
    let analysis = SoundAnalysis {
        project: row.get(first)?,
        media_id: row.get(first + 1)?,
        file_key: row.get(first + 2)?,
        engine_key: row.get(first + 3)?,
        facts: Value::Null,
    };
    Ok((analysis, row.get(first + 4)?))
}

fn parsed((mut analysis, facts): (SoundAnalysis, String)) -> Result<SoundAnalysis> {
    analysis.facts = serde_json::from_str(&facts)?;
    Ok(analysis)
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
) -> Result<Option<(SoundAnalysis, Vec<SoundMoment>)>> {
    let found =
        c.prepare_cached(sql)?.query_row(values, |r| Ok((r.get::<_, i64>(0)?, analysis_at(r, 1)?))).optional()?;
    let Some((id, row)) = found else { return Ok(None) };
    let moments = c
        .prepare_cached(MOMENTS_OF_ANALYSIS)?
        .query_map(params![id], |r| moment_at(r, 0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Some((parsed(row)?, moments)))
}

impl Store {
    /// Keeps a media item's analysis in place of the one before.
    ///
    /// # Errors
    /// [`Error::Db`], [`Error::Json`].
    pub async fn save_sound(&self, analysis: SoundAnalysis, moments: Vec<SoundMoment>) -> Result<()> {
        let facts = serde_json::to_string(&analysis.facts)?;
        self.run(move |c| {
            let tx = c.transaction()?;
            let SoundAnalysis { project, media_id, file_key, engine_key, .. } = &analysis;
            // Its moments go with it (ON DELETE CASCADE).
            tx.prepare_cached(DELETE_ANALYSIS)?.execute(params![project, media_id])?;
            let values = params![project, media_id, file_key, engine_key, facts, now_ms()];
            let id = tx.prepare_cached(INSERT_ANALYSIS)?.query_row(values, |r| r.get(0))?;
            insert_moments(&tx, id, project, media_id, &moments)?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    /// Adds moments to a media item's analysis and replaces its facts; false when it has none.
    ///
    /// # Errors
    /// [`Error::Db`], [`Error::Json`].
    pub async fn add_sound_moments(
        &self,
        project: String,
        media_id: String,
        facts: Value,
        moments: Vec<SoundMoment>,
    ) -> Result<bool> {
        let facts = serde_json::to_string(&facts)?;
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

    /// The analyses of these media items; items without one are left out.
    ///
    /// # Errors
    /// [`Error::Db`], [`Error::Json`].
    pub async fn sound_analyses(&self, project: String, media_ids: &[String]) -> Result<Vec<SoundAnalysis>> {
        let ids = serde_json::to_string(media_ids)?;
        self.run(move |c| {
            let rows = c
                .prepare_cached(OF_MEDIA)?
                .query_map(params![project, ids], |r| analysis_at(r, 0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows.into_iter().map(parsed).collect()
        })
        .await
    }

    /// An analysis of the same file by the same engine, with its moments, in any project.
    ///
    /// # Errors
    /// [`Error::Db`], [`Error::Json`].
    pub async fn sound_of_file(
        &self,
        file_key: String,
        engine_key: String,
    ) -> Result<Option<(SoundAnalysis, Vec<SoundMoment>)>> {
        self.run(move |c| with_moments(c, BY_FILE, params![file_key, engine_key])).await
    }

    /// The analysis of one media item, with all its moments.
    ///
    /// # Errors
    /// [`Error::Db`], [`Error::Json`].
    pub async fn sound_of_media(
        &self,
        project: String,
        media_id: String,
    ) -> Result<Option<(SoundAnalysis, Vec<SoundMoment>)>> {
        self.run(move |c| with_moments(c, OF_ONE, params![project, media_id])).await
    }

    /// Moments of a project, best first.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a cursor that names no moment of the project.
    pub async fn sound_moments(
        &self,
        project: String,
        filter: MomentFilter,
        page: PageRequest,
    ) -> Result<Page<ListedMoment>> {
        let media = (!filter.media_ids.is_empty()).then(|| serde_json::to_string(&filter.media_ids)).transpose()?;
        self.run(move |c| {
            let (score, id) = match &page.cursor {
                None => (f64::MAX, i64::MAX),
                Some(cursor) => c
                    .prepare_cached(CURSOR)?
                    .query_row(params![cursor, project], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?
                    .ok_or_else(|| Error::Invalid("The list changed since that page. Start again.".into()))?,
            };
            let values = params![project, score, id, media, filter.kind, filter.emotion, page.fetch()];
            let rows = c
                .prepare_cached(PAGE)?
                .query_map(values, |r| {
                    Ok(ListedMoment { id: r.get(0)?, media_id: r.get(1)?, moment: moment_at(r, 2)? })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Page::from_rows(rows, &page, |m| m.id.clone()))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::store::{query_plan, test_support};

    fn analysis(project: &str, media: &str, file: &str) -> SoundAnalysis {
        SoundAnalysis {
            project: project.into(),
            media_id: media.into(),
            file_key: file.into(),
            engine_key: "e1".into(),
            facts: json!({ "n": 1 }),
        }
    }

    fn moment(kind: &str, start: f64, score: f64) -> SoundMoment {
        SoundMoment { kind: kind.into(), label: kind.into(), start_s: start, end_s: start + 1.0, score }
    }

    fn starts(page: &Page<ListedMoment>) -> Vec<f64> {
        page.items.iter().map(|m| m.moment.start_s).collect()
    }

    fn all() -> MomentFilter {
        MomentFilter { emotion: true, ..MomentFilter::default() }
    }

    #[tokio::test]
    async fn moments_page_best_first_by_keyset_and_filter() {
        let (store, _dir) = test_support::store().await;
        let p = || "p".to_owned();
        let of_a = vec![moment("laughter", 1.0, 0.9), moment("pause", 2.0, 0.5), moment("emotion", 3.0, 0.8)];
        store.save_sound(analysis("p", "a", "fa"), of_a).await.unwrap();
        // Two equal scores: the key still tells the pages apart.
        let of_b = vec![moment("pause", 4.0, 0.5), moment("laughter", 5.0, 0.7)];
        store.save_sound(analysis("p", "b", "fb"), of_b).await.unwrap();
        store.save_sound(analysis("q", "c", "fc"), vec![moment("laughter", 6.0, 1.0)]).await.unwrap();

        let first = store.sound_moments(p(), all(), PageRequest::new(None, Some(2)).unwrap()).await.unwrap();
        assert_eq!(starts(&first), [1.0, 3.0]);
        let cursor = first.next_cursor.clone();
        let second = store.sound_moments(p(), all(), PageRequest::new(cursor, Some(2)).unwrap()).await.unwrap();
        assert_eq!(starts(&second), [5.0, 4.0]);
        let third = store
            .sound_moments(p(), all(), PageRequest::new(second.next_cursor.clone(), Some(2)).unwrap())
            .await
            .unwrap();
        assert_eq!((starts(&third), third.next_cursor), (vec![2.0], None));

        let of = |filter| store.sound_moments(p(), filter, PageRequest::first());
        let without = of(MomentFilter::default()).await.unwrap();
        assert!(without.items.iter().all(|m| m.moment.kind != "emotion"));
        let paused = of(MomentFilter { kind: Some("pause".into()), ..all() }).await.unwrap();
        assert_eq!(starts(&paused), [4.0, 2.0]);
        let one = of(MomentFilter { media_ids: vec!["b".into()], ..all() }).await.unwrap();
        assert_eq!(starts(&one), [5.0, 4.0]);
        let other = PageRequest::new(first.next_cursor, None).unwrap();
        assert!(matches!(store.sound_moments("q".into(), all(), other).await, Err(Error::Invalid(_))));
    }

    #[tokio::test]
    async fn an_analysis_is_replaced_added_to_and_found_by_its_file() {
        let (store, _dir) = test_support::store().await;
        let p = || "p".to_owned();
        store.save_sound(analysis("p", "a", "fa"), vec![moment("laughter", 1.0, 0.9)]).await.unwrap();
        store.save_sound(analysis("p", "a", "fa2"), vec![moment("pause", 2.0, 0.5)]).await.unwrap();
        let more = vec![moment("sound", 3.0, 0.6)];
        assert!(store.add_sound_moments(p(), "a".into(), json!({ "n": 2 }), more).await.unwrap());
        assert!(!store.add_sound_moments(p(), "z".into(), json!({}), vec![]).await.unwrap());
        let listed = store.sound_moments(p(), all(), PageRequest::first()).await.unwrap();
        assert_eq!(starts(&listed), [3.0, 2.0]);

        let kept = store.sound_analyses(p(), &["a".into(), "z".into()]).await.unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!((kept[0].file_key.as_str(), &kept[0].facts), ("fa2", &json!({ "n": 2 })));
        assert!(store.sound_of_file("fa".into(), "e1".into()).await.unwrap().is_none(), "replaced");
        assert!(store.sound_of_file("fa2".into(), "e2".into()).await.unwrap().is_none(), "another engine");
        let (found, moments) = store.sound_of_file("fa2".into(), "e1".into()).await.unwrap().unwrap();
        assert_eq!((found.media_id.as_str(), moments.len()), ("a", 2));
        assert_eq!(store.sound_of_media(p(), "a".into()).await.unwrap(), Some((found, moments)));
        assert_eq!(store.sound_of_media("q".into(), "a".into()).await.unwrap(), None);
    }

    #[test]
    fn sound_queries_use_their_indexes_and_the_page_does_not_sort() {
        let conn = test_support::connection();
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
