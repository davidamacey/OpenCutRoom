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

fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(V1), M::up(V2), M::up(V3)])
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

    #[test]
    fn migrations_are_valid() {
        migrations().validate().unwrap();
    }

    #[test]
    fn empty_database_reaches_the_latest_version_and_stays_there() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(migrations().pending_migrations(&conn).unwrap(), 0);
    }
}
