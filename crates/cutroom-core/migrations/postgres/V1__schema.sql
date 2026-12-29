-- The store's tables as the nine SQLite migrations leave them (crates/cutroom-core/src/store/sqlite/migrations.rs), and
-- `instance`.
-- A released file is never edited: a change is a new file here and a new SQLite entry, in one commit.
-- Each index names the query that needs it.

-- How many servers have claimed this database, one after the other. It is about the database itself, so it is in no other
-- store and is not moved. One row, read and raised by its key (postgres::instance::CLAIM, NEWEST_CLAIM).
CREATE TABLE instance (
    id bigint PRIMARY KEY CHECK (id = 1),
    claims bigint NOT NULL
);

CREATE TABLE settings (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    key text NOT NULL UNIQUE,              -- settings::UPSERT
    value text NOT NULL,                   -- JSON
    updated_at bigint NOT NULL
);

CREATE TABLE jobs (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id uuid NOT NULL UNIQUE,        -- jobs::BY_PUBLIC_ID, KEY_OF; takes::JOB_OF
    kind text NOT NULL,
    project text,                          -- the engine's project id
    state text NOT NULL CHECK (state IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')),
    progress double precision NOT NULL DEFAULT 0 CHECK (progress >= 0 AND progress <= 1),
    message text,
    input text NOT NULL,                   -- JSON
    result text,                           -- JSON
    error text,
    created_at bigint NOT NULL,
    updated_at bigint NOT NULL
);
-- jobs::LIST_PROJECT: WHERE project = ? AND id < ? ORDER BY id DESC
CREATE INDEX jobs_project_id ON jobs (project, id);
-- jobs::RECENT_OF_KIND, RECENT_WITH_INPUT: WHERE kind = ? ORDER BY id DESC
CREATE INDEX jobs_kind_id ON jobs (kind, id);
-- jobs::RECENT_OF_KIND_IN_PROJECT: WHERE project = ? AND kind = ? ORDER BY id DESC
CREATE INDEX jobs_project_kind_id ON jobs (project, kind, id);
-- jobs::UNFINISHED_IN_PROJECT: WHERE project = ? AND state IN (...) ORDER BY id DESC. jobs::FAIL_UNFINISHED reads it
-- whole, as it holds the unfinished jobs and no others; SQLite has a second index for that.
CREATE INDEX jobs_unfinished_project ON jobs (project, id) WHERE state IN ('queued', 'running');
-- jobs::PRUNE: WHERE state IN (...) AND updated_at < ? ORDER BY updated_at
CREATE INDEX jobs_finished_updated ON jobs (updated_at) WHERE state IN ('succeeded', 'failed', 'cancelled');

CREATE TABLE sessions (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    token_hash bytea NOT NULL UNIQUE,      -- sessions::FIND, DELETE
    created_at bigint NOT NULL,
    expires_at bigint NOT NULL
);
-- sessions::PURGE: WHERE expires_at < ? ORDER BY expires_at
CREATE INDEX sessions_expires ON sessions (expires_at);

CREATE TABLE takes (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id uuid NOT NULL UNIQUE,        -- takes::BY_PUBLIC_ID, MARK_USED, KEY_OF
    project text NOT NULL,
    clip text,                             -- the engine's clip id the take is for, if any
    media_id text NOT NULL,                -- the engine's media id of the generated file
    job_id bigint REFERENCES jobs (id) ON DELETE SET NULL,
    provider text NOT NULL,
    model text,
    prompt text NOT NULL,
    used_at bigint,
    created_at bigint NOT NULL
);
-- takes::LIST_OF_CLIP, IN_USE: WHERE project = ? AND clip = ? AND id < ? ORDER BY id DESC
CREATE INDEX takes_project_clip_id ON takes (project, clip, id);
-- takes::LIST_LOOSE: WHERE project = ? AND clip IS NULL AND id < ? ORDER BY id DESC. The index above finds these rows
-- too, but an IS NULL test does not give their order.
CREATE INDEX takes_loose_project_id ON takes (project, id) WHERE clip IS NULL;
-- foreign key to jobs (ON DELETE SET NULL)
CREATE INDEX takes_job ON takes (job_id);

CREATE TABLE suite_links (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project text NOT NULL,
    media_id text NOT NULL,
    service text NOT NULL,                 -- 'openprocessor'
    remote_id text NOT NULL,               -- the item's id in that service
    created_at bigint NOT NULL,
    op_project text,                       -- the OpenProcessor library slug, for service 'openprocessor'
    file_name text,                        -- the original's name in the library
    caption text,
    people text,                           -- JSON: [{name, confirmed}]
    place text,                            -- a name, never coordinates
    taken_local text,
    favourite boolean NOT NULL DEFAULT false,
    stack_id text,                         -- the library's stack of near copies
    analysis text,                         -- JSON: what the library found in a video
    read_at bigint,                        -- NULL: the library is still to be asked
    UNIQUE (project, service, remote_id)   -- suite_links::UPSERT, SET_FACTS
);
-- suite_links::BY_REMOTE: WHERE service = ? AND remote_id = ? ORDER BY id DESC
CREATE INDEX suite_links_remote_id ON suite_links (service, remote_id, id);
-- suite_links::FACTS_OF_MEDIA: WHERE project = ? AND service = ? AND media_id = ANY(?)
CREATE INDEX suite_links_project_media ON suite_links (project, service, media_id);

CREATE TABLE transcribe_links (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project text NOT NULL,                 -- the engine's project id
    media_id text NOT NULL,                -- the engine's media id
    file_uuid text NOT NULL,               -- the OpenTranscribe file
    created_at bigint NOT NULL,
    UNIQUE (project, media_id)             -- transcribe_links::UPSERT, FIND, DELETE
);

CREATE TABLE media_facts (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project text NOT NULL,                 -- the engine's project id
    media_id text NOT NULL,                -- the engine's media id
    rating smallint NOT NULL DEFAULT 0 CHECK (rating BETWEEN 0 AND 5),  -- 0: not rated
    keywords text NOT NULL DEFAULT '[]',   -- JSON: [text]
    measured text,                         -- JSON: what was measured in a file the library does not have
    UNIQUE (project, media_id)             -- media_facts::SET_MARKS, SET_MEASURED, OF_MEDIA
);

CREATE TABLE sound_analyses (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project text NOT NULL,                 -- the engine's project id
    media_id text NOT NULL,                -- the engine's media id
    file_key text NOT NULL,                -- the recording: its file, size, time and track
    engine_key text NOT NULL,              -- the audio engine's version, models and what it offered
    facts text NOT NULL,                   -- JSON: about the file as a whole
    created_at bigint NOT NULL,
    UNIQUE (project, media_id)             -- sound_facts::UPSERT_ANALYSIS, SET_FACTS, OF_MEDIA, OF_ONE
);
-- sound_facts::BY_FILE: WHERE file_key = ? AND engine_key = ?. A hash index, as file_key holds a whole path: an entry of
-- the usual kind may not be longer than about 2700 bytes.
CREATE INDEX sound_analyses_file ON sound_analyses USING hash (file_key);

CREATE TABLE sound_moments (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id uuid NOT NULL UNIQUE,        -- sound_facts::CURSOR
    analysis_id bigint NOT NULL REFERENCES sound_analyses (id) ON DELETE CASCADE,
    project text NOT NULL,
    media_id text NOT NULL,
    kind text NOT NULL,
    label text NOT NULL,
    start_s double precision NOT NULL,
    end_s double precision NOT NULL,
    score double precision NOT NULL CHECK (score >= 0 AND score <= 1)
);
-- sound_facts::PAGE: WHERE project = ? AND (score, id) < (?, ?) ORDER BY score DESC, id DESC
CREATE INDEX sound_moments_project ON sound_moments (project, score, id);
-- sound_facts::MOMENTS_OF_ANALYSIS (ORDER BY id), DELETE_MOMENTS, and the foreign key (ON DELETE CASCADE)
CREATE INDEX sound_moments_analysis ON sound_moments (analysis_id, id);
