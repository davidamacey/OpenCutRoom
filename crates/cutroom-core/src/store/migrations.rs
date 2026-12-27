//! Forward-only schema migrations. A released entry is never edited; a change is a new entry at the end.
//! Each index names the query that needs it.

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

use crate::Result;

const V1: &str = "
CREATE TABLE settings (
    id INTEGER PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,              -- settings::upsert (ON CONFLICT(key)) uses the unique index
    value TEXT NOT NULL,                   -- JSON
    updated_at INTEGER NOT NULL
) STRICT;

CREATE TABLE jobs (
    id INTEGER PRIMARY KEY,
    public_id TEXT NOT NULL UNIQUE,        -- jobs::get, jobs::cancel, cursor lookup
    kind TEXT NOT NULL,
    project TEXT,                          -- the engine's project id
    state TEXT NOT NULL CHECK (state IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')),
    progress REAL NOT NULL DEFAULT 0 CHECK (progress >= 0 AND progress <= 1),
    message TEXT,
    input TEXT NOT NULL,                   -- JSON
    result TEXT,                           -- JSON
    error TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;
-- jobs::list with a project: WHERE project = ? AND id < ? ORDER BY id DESC
CREATE INDEX jobs_project_id ON jobs (project, id);
-- jobs::fail_unfinished at start: WHERE state IN ('queued', 'running')
CREATE INDEX jobs_unfinished ON jobs (state) WHERE state IN ('queued', 'running');

CREATE TABLE sessions (
    id INTEGER PRIMARY KEY,
    token_hash BLOB NOT NULL UNIQUE,       -- sessions::find, sessions::delete
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
) STRICT;
-- sessions::purge_expired: WHERE expires_at < ?
CREATE INDEX sessions_expires ON sessions (expires_at);

CREATE TABLE takes (
    id INTEGER PRIMARY KEY,
    public_id TEXT NOT NULL UNIQUE,        -- takes::get, cursor lookup
    project TEXT NOT NULL,
    clip TEXT,                             -- the engine's clip id the take is for, if any
    media_id TEXT NOT NULL,                -- the engine's media id of the generated file
    job_id INTEGER REFERENCES jobs (id) ON DELETE SET NULL,
    provider TEXT NOT NULL,
    model TEXT,
    prompt TEXT NOT NULL,
    used_at INTEGER,
    created_at INTEGER NOT NULL
) STRICT;
-- takes::list: WHERE project = ? AND clip IS ? AND id < ? ORDER BY id DESC
CREATE INDEX takes_project_clip_id ON takes (project, clip, id);
-- foreign key to jobs (ON DELETE SET NULL)
CREATE INDEX takes_job ON takes (job_id);

CREATE TABLE suite_links (
    id INTEGER PRIMARY KEY,
    project TEXT NOT NULL,
    media_id TEXT NOT NULL,
    service TEXT NOT NULL,                 -- 'openprocessor'
    remote_id TEXT NOT NULL,               -- the item's id in that service
    created_at INTEGER NOT NULL,
    UNIQUE (project, service, remote_id)   -- suite_links::upsert
) STRICT;
-- suite_links::list: WHERE project = ? AND id > ? ORDER BY id
CREATE INDEX suite_links_project_id ON suite_links (project, id);
";

/// The library a pulled item came from, and the lookup "where is this library item used" across projects.
const V2: &str = "
ALTER TABLE suite_links ADD COLUMN op_project TEXT;   -- the OpenProcessor library slug, for service 'openprocessor'
-- suite_links::by_remote: WHERE service = ? AND remote_id = ? ORDER BY id DESC
CREATE INDEX suite_links_remote_id ON suite_links (service, remote_id, id);
";

/// Which `OpenTranscribe` file holds an engine media item's voice context (editing cues). Engine ids are references.
const V3: &str = "
CREATE TABLE transcribe_links (
    id INTEGER PRIMARY KEY,
    project TEXT NOT NULL,                 -- the engine's project id
    media_id TEXT NOT NULL,                -- the engine's media id
    file_uuid TEXT NOT NULL,               -- the OpenTranscribe file
    created_at INTEGER NOT NULL,
    UNIQUE (project, media_id)             -- transcribe_links::upsert, find, delete
) STRICT;
";

/// The per-project list of `suite_links` had no caller, so the index that served it goes.
const V4: &str = "DROP INDEX suite_links_project_id;";

/// The export list reads jobs by kind, however many jobs of other kinds are newer.
const V5: &str = "
-- jobs::recent_of_kinds: WHERE kind = ? ORDER BY id DESC
CREATE INDEX jobs_kind_id ON jobs (kind, id);
-- jobs::recent_of_kinds in a project: WHERE project = ? AND kind = ? ORDER BY id DESC
CREATE INDEX jobs_project_kind_id ON jobs (project, kind, id);
";

/// Finished jobs are removed once they are old.
const V6: &str = "
-- jobs::insert removes them: WHERE state IN ('succeeded', 'failed', 'cancelled') AND updated_at < ?
CREATE INDEX jobs_finished_updated ON jobs (updated_at) WHERE state IN ('succeeded', 'failed', 'cancelled');
";

/// The assistant's and the tool server's "what is this project waiting for".
const V7: &str = "
-- jobs::unfinished_jobs: WHERE project = ? AND state IN ('queued', 'running') ORDER BY id DESC
CREATE INDEX jobs_unfinished_project ON jobs (project, id) WHERE state IN ('queued', 'running');
";

/// What the library said about a pulled item, and what the editor and our own measuring say about any media item.
const V8: &str = "
ALTER TABLE suite_links ADD COLUMN file_name TEXT;    -- the original's name in the library
ALTER TABLE suite_links ADD COLUMN caption TEXT;
ALTER TABLE suite_links ADD COLUMN people TEXT;       -- JSON: [{name, confirmed}]
ALTER TABLE suite_links ADD COLUMN place TEXT;        -- a name, never coordinates
ALTER TABLE suite_links ADD COLUMN taken_local TEXT;
ALTER TABLE suite_links ADD COLUMN favourite INTEGER NOT NULL DEFAULT 0 CHECK (favourite IN (0, 1));
ALTER TABLE suite_links ADD COLUMN stack_id TEXT;     -- the library's stack of near copies
ALTER TABLE suite_links ADD COLUMN analysis TEXT;     -- JSON: what the library found in a video
ALTER TABLE suite_links ADD COLUMN read_at INTEGER;   -- NULL: the library is still to be asked
-- suite_links::library_facts: WHERE project = ? AND service = ? AND media_id IN (...)
CREATE INDEX suite_links_project_media ON suite_links (project, service, media_id);

CREATE TABLE media_facts (
    id INTEGER PRIMARY KEY,
    project TEXT NOT NULL,                 -- the engine's project id
    media_id TEXT NOT NULL,                -- the engine's media id
    rating INTEGER NOT NULL DEFAULT 0 CHECK (rating BETWEEN 0 AND 5),  -- 0: not rated
    keywords TEXT NOT NULL DEFAULT '[]',   -- JSON: [text]
    measured TEXT,                         -- JSON: what was measured in a file the library does not have
    UNIQUE (project, media_id)             -- media_facts::SET_MARKS, SET_MEASURED, OF_MEDIA
) STRICT;
";

/// What the audio engine found in a recording: one analysis per media item, and its moments.
const V9: &str = "
CREATE TABLE sound_analyses (
    id INTEGER PRIMARY KEY,
    project TEXT NOT NULL,                 -- the engine's project id
    media_id TEXT NOT NULL,                -- the engine's media id
    file_key TEXT NOT NULL,                -- the recording: its file, size, time and track
    engine_key TEXT NOT NULL,              -- the audio engine's version, models and what it offered
    facts TEXT NOT NULL,                   -- JSON: about the file as a whole
    created_at INTEGER NOT NULL,
    UNIQUE (project, media_id)             -- sound_facts::DELETE_ANALYSIS, SET_FACTS, OF_MEDIA
) STRICT;
-- sound_facts::BY_FILE: WHERE file_key = ? AND engine_key = ?
CREATE INDEX sound_analyses_file ON sound_analyses (file_key, engine_key);

CREATE TABLE sound_moments (
    id INTEGER PRIMARY KEY,
    public_id TEXT NOT NULL UNIQUE,        -- sound_facts::CURSOR
    analysis_id INTEGER NOT NULL REFERENCES sound_analyses (id) ON DELETE CASCADE,
    project TEXT NOT NULL,
    media_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    label TEXT NOT NULL,
    start_s REAL NOT NULL,
    end_s REAL NOT NULL,
    score REAL NOT NULL CHECK (score >= 0 AND score <= 1)
) STRICT;
-- sound_facts::PAGE: WHERE project = ? AND (score, id) < (?, ?) ORDER BY score DESC, id DESC
CREATE INDEX sound_moments_project ON sound_moments (project, score, id);
-- sound_facts::MOMENTS_OF_ANALYSIS, and the foreign key (ON DELETE CASCADE)
CREATE INDEX sound_moments_analysis ON sound_moments (analysis_id);
";

fn migrations() -> Migrations<'static> {
    Migrations::new([V1, V2, V3, V4, V5, V6, V7, V8, V9].map(M::up).to_vec())
}

/// Brings `conn`'s schema to the latest version.
///
/// # Errors
/// [`crate::Error::Migration`] when a migration fails; the transaction is rolled back.
pub fn migrate(conn: &mut Connection) -> Result<()> {
    migrations().to_latest(conn)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One row in every table of schema version 1.
    const V1_ROWS: &str = "
        INSERT INTO settings (key, value, updated_at) VALUES ('k', '1', 10);
        INSERT INTO jobs (id, public_id, kind, project, state, input, result, created_at, updated_at)
            VALUES (7, 'job-1', 'film_export', 'p', 'succeeded', 'null', '{}', 10, 11);
        INSERT INTO sessions (token_hash, created_at, expires_at) VALUES (x'01', 10, 20);
        INSERT INTO takes (public_id, project, media_id, job_id, provider, prompt, created_at)
            VALUES ('take-1', 'p', 'm', 7, 'hearth', 'a boat', 10);
        INSERT INTO suite_links (project, media_id, service, remote_id, created_at)
            VALUES ('p', 'm', 'openprocessor', 'a1', 10);
    ";

    fn one<T: rusqlite::types::FromSql>(conn: &Connection, sql: &str) -> T {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn migrations_are_valid() {
        migrations().validate().unwrap();
    }

    /// A database written by schema 1 and then by schema 3 (the one before this change) keeps every row.
    #[test]
    fn upgrading_a_populated_database_keeps_every_row() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
        migrations().to_version(&mut conn, 1).unwrap();
        conn.execute_batch(V1_ROWS).unwrap();
        migrations().to_version(&mut conn, 3).unwrap();
        conn.execute_batch(
            "UPDATE suite_links SET op_project = 'family';
             INSERT INTO transcribe_links (project, media_id, file_uuid, created_at) VALUES ('p', 'm', 'f', 12);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        for table in ["settings", "jobs", "sessions", "takes", "suite_links", "transcribe_links"] {
            assert_eq!(one::<i64>(&conn, &format!("SELECT COUNT(*) FROM {table}")), 1, "{table}");
        }
        assert_eq!(one::<i64>(&conn, "SELECT job_id FROM takes"), 7);
        assert_eq!(one::<String>(&conn, "SELECT result FROM jobs"), "{}");
        assert_eq!(one::<String>(&conn, "SELECT op_project FROM suite_links"), "family");
        let dropped = "SELECT COUNT(*) FROM sqlite_schema WHERE name = 'suite_links_project_id'";
        assert_eq!(one::<i64>(&conn, dropped), 0);
    }

    /// An item pulled before its facts were kept is marked as still to be read.
    #[test]
    fn links_from_before_the_facts_are_kept_and_wait_to_be_read() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrations().to_version(&mut conn, 7).unwrap();
        conn.execute_batch(V1_ROWS).unwrap();
        migrate(&mut conn).unwrap();
        let kept = "SELECT COUNT(*) FROM suite_links WHERE remote_id = 'a1' AND media_id = 'm' AND read_at IS NULL \
                    AND caption IS NULL AND favourite = 0";
        assert_eq!(one::<i64>(&conn, kept), 1);
        assert!(conn.execute("INSERT INTO media_facts (project, media_id, rating) VALUES ('p', 'm', 6)", []).is_err());
    }

    #[test]
    fn empty_database_reaches_the_latest_version_and_stays_there() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(migrations().pending_migrations(&conn).unwrap(), 0);
    }
}
