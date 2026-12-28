-- The tool keys as the SQLite migrations leave them (crates/cutroom-tools/src/store/sqlite.rs). A released file is never
-- edited: a change is a new file here and a new SQLite entry, in one commit.

CREATE TABLE tool_keys (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id uuid NOT NULL UNIQUE,        -- KEY_OF, DELETE
    name text NOT NULL,
    scope text NOT NULL CHECK (scope IN ('read', 'read+run')),
    key_hash bytea NOT NULL UNIQUE,        -- FIND
    hint text NOT NULL,
    created_at bigint NOT NULL,
    last_used_at bigint
);

CREATE TABLE tool_requests (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    key_id bigint NOT NULL REFERENCES tool_keys (id) ON DELETE CASCADE,
    request_id text NOT NULL,
    args_hash bytea NOT NULL,
    answer text NOT NULL,
    created_at bigint NOT NULL,
    UNIQUE (key_id, request_id)            -- RECALL, REMEMBER, and the foreign key
);
-- FORGET: WHERE created_at < ? ORDER BY created_at
CREATE INDEX tool_requests_age ON tool_requests (created_at);
