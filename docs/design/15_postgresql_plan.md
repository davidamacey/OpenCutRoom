# Plan: PostgreSQL for the server build

State on 2026-12-28: approved (decisions in §9). All four steps are built. The tests that need a server, a fresh
install and the browser tests pass on PostgreSQL 18. It ships in the release after 0.3.0. It details §7.1 of the suite's shared platform plan
(`open-suite/docs/plans/shared_platform_plan.md`), which the owner approved, and corrects it where §9 says so.

## 1. Outcome

- The Docker app keeps its own store in PostgreSQL 18 when a database host is set. The desktop app and any install
  without one keep SQLite. One codebase, one API, the same answers.
- Projects, timelines and media stay in the engine's own files in both builds. Nothing here touches them.
- An existing install changes only when its owner runs one command, and can go back.

**Not in this plan:** TLS to the database, a pooler in transaction mode (the instance lock of §4.4 needs a session),
several `cutroom` servers on one database, moving from PostgreSQL back to SQLite with newer rows.

## 2. Today

Two SQLite files, two pools, two migration lists.

| File | Tables | Code | Pool |
| --- | --- | --- | --- |
| `<data>/cutroom.sqlite` | the first nine below | `crates/cutroom-core/src/store/` | 8, 5 s wait |
| `<data>/tool_keys.sqlite` | `tool_keys`, `tool_requests` (the last two) | `crates/cutroom-tools/src/store.rs` | 2, 5 s wait |

The store has 37 public query methods, the key store 7. Every key is an integer inside and a UUID or hash outside.

| Table | Queries | Index each uses |
| --- | --- | --- |
| `settings` | read all; upsert by key | small table read whole; unique `key` |
| `jobs` | page of all, of a project; newest of a kind, also in a project; unfinished of a project; one by key or public id; start, progress, finish; fail unfinished; prune old | primary key, `public_id`, `jobs_project_id`, `jobs_kind_id`, `jobs_project_kind_id`, `jobs_unfinished_project`, `jobs_unfinished`, `jobs_finished_updated` |
| `sessions` | find, delete, purge expired | unique `token_hash`, `sessions_expires` |
| `takes` | page of a clip or of no clip; the one in use; one by key or public id; mark used | `takes_project_clip_id`, primary key, `public_id`; `takes_job` serves the foreign key |
| `suite_links` | batch upsert; where an item is used; set and read library facts | unique `(project, service, remote_id)`, `suite_links_remote_id`, `suite_links_project_media` |
| `transcribe_links` | upsert, find, delete | unique `(project, media_id)` |
| `media_facts` | upsert marks, upsert measured, read a page's media | unique `(project, media_id)` |
| `sound_analyses` | replace, set facts, read by media or by file | unique `(project, media_id)`, `sound_analyses_file` |
| `sound_moments` | insert, of an analysis, page by `(score, id)`, cursor | `sound_moments_analysis`, `sound_moments_project`, `public_id` |
| `tool_keys` | insert below a limit, find by hash, touch, page, delete | unique `key_hash`, `public_id`, primary key |
| `tool_requests` | recall, remember, forget old | unique `(key_id, request_id)`, `tool_requests_age` |

No query sorts or compares text by order, only by equality, so the database's locale does not matter.

**Found while reading:**

1. SQLite gives a new row the highest id in use plus one. So when the newest tool key is deleted, the next key gets
   its id, and with it the answers kept for the deleted key until they age out. A call with the same request id and
   arguments would return one. Step 1 fixed it: deleting a key deletes its answers, and ids are never reused, because an
   answer can also arrive after the next key exists.
2. `docker/entrypoint.sh` always creates an empty `cutroom.sqlite`. With PostgreSQL it must not (§4.3).
3. `cutroom services` (`./opencutroom.sh health`) opens the store in a second process beside the running server. So the
   instance lock belongs to `serve`, never to opening the store.

## 3. Libraries

| Crate | Pin | Rust | Used for |
| --- | --- | --- | --- |
| `tokio-postgres` | 0.7.19, `with-uuid-1` | 1.85 | the driver; connects with `NoTls` [d1] |
| `deadpool-postgres` | 0.15.0 | 1.85 | the bounded pool; caches prepared statements per connection [d2] |
| `refinery` | 0.10.0, `tokio-postgres` | 1.92 | the migration runner [d3] |

- **Why these.** `deadpool-postgres` 0.15 is built on `deadpool` 0.13.1, which `deadpool-sqlite` already brings, so
  size, waits and errors behave as they do today. The released SQLite code stays as it is.
- **Why not `sqlx` 0.9.1:** it needs Rust 1.94, would replace all working store code, and its SQL still differs per
  database.
- **Rust:** the workspace's `rust-version` goes from 1.90 to 1.92 for `refinery`. The image and CI build with 1.100.1.
  The desktop workspace is raised too, as it builds these crates, but it never enables the feature.
- **New in the server's tree:** 31 crates, most of them small parts of the driver and of `refinery`. None reaches the
  desktop app.
- **Checked in a scratch crate:** the pins resolve together with `rusqlite` 0.43, `rusqlite_migration` 2.9 and
  `deadpool-sqlite` 0.15, and `cargo deny` passes licences, bans and sources with this repo's `deny.toml`.
  A pool, the embedded migrations and the lock on the migrating session pass clippy under this workspace's lints. No
  database was involved.

**What `refinery` does** (read in the source of `refinery-core` 0.10.2): each migration and its history row are one
transaction; a changed or missing released migration stops the run; the history table's name can be set. Neither its
docs nor its source guard against two runs at once, so we take a lock first (§4.2).

## 4. Design

### 4.1 Shape

- `Store` stays the only public type, with the same methods. Inside it is an enum: `Sqlite`, and `Postgres` under the
  Cargo feature `postgres`. Each method dispatches with one small macro.
- Types, JSON encoding, the clock (`now_ms`), clamping, cursors and page building stay in the shared
  `store/<table>.rs`. Only SQL and row reading move to `store/sqlite/<table>.rs` and `store/postgres/<table>.rs`.
- `Store::open(path)` stays, for SQLite and today's tests. `Store::connect(&Config)` chooses.
- `cutroom-tools` is split the same way and uses the same database with its own pool of 2 and its own history table. Its
  pool is a `cutroom_core::postgres::Database`, so building one exists once.
- The feature is off by default. `cutroom-server/postgres` turns it on in both crates, and the `Dockerfile` builds with
  it. A build without it refuses to start when a host is set.

### 4.2 Schema and migrations

- PostgreSQL starts at today's final schema: `crates/cutroom-core/migrations/postgres/V1__schema.sql` and
  `crates/cutroom-tools/migrations/postgres/V1__tool_keys.sql`. It does not replay the nine SQLite steps.
- **Indexes that differ from SQLite's:** `jobs_unfinished` is left out, as `jobs_unfinished_project` holds the same rows;
  `takes_loose_project_id` is new (below); `sound_moments_analysis` ends in `id`, the order it is read in;
  `sound_analyses_file` is a hash index, as an ordinary entry may not hold a long path.
- `tool_requests.key_id` is a foreign key that deletes, where SQLite uses a transaction.
- Everything is in a schema `cutroom`, not `public`, so a restore can replace it whole (§6).
- One lock, `pg_advisory_lock`, is held by the session that migrates; both history tables use it
  (`cutroom_schema_history`, `tools_schema_history`). Advisory locks are local to a database [p1].
- From then on a schema change is two files, one per database, in one commit. A test compares the tables and columns of
  both, `instance` (§4.4) apart, so one cannot be forgotten. Another holds the checksums of released PostgreSQL files.

| SQLite | PostgreSQL |
| --- | --- |
| `INTEGER PRIMARY KEY`, `last_insert_rowid()` | `bigint GENERATED ALWAYS AS IDENTITY`, `RETURNING id` |
| text UUIDs, `BLOB`, 0 or 1, `REAL` | `uuid`, `bytea`, `boolean`, `double precision` |
| JSON as text, times as integer ms | the same: `text`, `bigint` |
| `IN (SELECT value FROM json_each(?))` | `= ANY($n)` |
| `clip IS ?` | two statements, `clip = $2` and `clip IS NULL`. The second gets a partial index `(project, id) WHERE clip IS NULL`, as an `IS NULL` test is not expected to give the index order; the plan test decides |
| `used_at DESC` puts empty last | `DESC NULLS LAST` |
| text may hold a zero byte | cannot be stored [p2]. `Store` removes it from free text and refuses it in ids, for both databases |

**One writer becomes many.** These are safe today only because SQLite takes one writer at a time:

| Place | On PostgreSQL |
| --- | --- |
| `save_sound` deletes, then inserts | two at once would hit the unique key. Upsert the analysis (which locks its row), then replace its moments |
| a tool key is added while fewer than the limit exist | a transaction-level advisory lock around count and insert |
| `write_settings`, batches of links | one statement over `unnest`, keys in a fixed order, the last of a repeated key wins |
| `insert_take` looks up its job, then inserts | read the job `FOR KEY SHARE` in the same transaction, as pruning may remove it |

### 4.3 Configuration

| Variable | Meaning |
| --- | --- |
| `CUTROOM_DB_HOST` | empty: SQLite. Set: PostgreSQL |
| `CUTROOM_DB_PORT`, `CUTROOM_DB_NAME`, `CUTROOM_DB_USER` | default 5432, `opencutroom`, `opencutroom` |
| `CUTROOM_DB_PASSWORD_FILE` | the password's file, required with a host. No plain-value form |

- The driver's configuration is built directly, not through `deadpool_postgres::Config`, whose `Debug` prints the
  password.
- **Refusals at start,** each naming the command that solves it: a host without a password file; a host in a build
  without the feature; a host while a `cutroom.sqlite` that is not empty lies unmoved in the data folder.
- `entrypoint.sh` makes `cutroom.sqlite` only when no host is set.
- **The assistant cannot read the password.** No child process inherits a `CUTROOM_*` variable
  (`crates/cutroom-engine/src/launch.rs`), and `/run/secrets` is closed in `docker/claude-managed-settings.json`. The
  file also joins the list in `crates/cutroom-server/src/assistant.rs`. A test covers each.

### 4.4 Connections and failures

- Pool 8, tool keys 2, the instance lock 1: 11 at most, plus one for `health` or a move. The suite's server allows
  this app 40.
- Waits for a connection and for connecting are 5 s. Every session starts with `statement_timeout` 15 s,
  `lock_timeout` 5 s and `idle_in_transaction_session_timeout` 30 s, set per session as the docs advise [p3]. Migration
  uses its own limit of 10 minutes, and the move needs one too.
- Deletes by age (old jobs, expired sessions, old answers) take the oldest 100 at a time. A prepared statement is planned
  without its values, and for an open range the planner may then prefer to read the whole table.
- A full pool, a refused or lost connection and a server that is shutting down all become `Error::Busy`: 503 with
  `Retry-After`. Other failures stay 500. The suite, generation and sound routes wrap store errors in types of their own
  and still answer 500 for all of them; a follow-up gives those a "busy" too. The pool drops closed connections itself, so a database restart needs no app
  restart.
- **One server per database.** `serve` takes a session advisory lock on a connection of its own before it migrates and
  before it fails unfinished jobs. A second server waits 30 s, then stops with a clear message. If the connection drops,
  it takes the lock again; if another server has it by then, or had it in between, this one shuts down. Each claim raises
  a number in the table `instance`, which no other store has, and the lock taken again is compared with the claim's own.
  A start also stops as soon as the claim is lost, before it fails any job.
- **A job that ends during an outage** keeps trying to record its end, at most 10 s apart, until it can or the app stops.
  Its lane is free meanwhile. A submit that fails removes the row it may have left, since a commit can go through while its
  answer is lost.

## 5. Tests

- **One contract suite, both stores.** Today's behaviour tests move to `store/contract/`, written only against `Store`.
  A macro makes two tests of each case: `sqlite::<case>` and `postgres::<case>`. The few that change rows by hand
  (an old job, a broken result, a refused batch) use a small fixture per database. `cutroom-tools` does the same.
- **New cases, each seen to fail first:** two `save_sound` at once; the key limit under 20 parallel inserts; a zero
  byte; a repeated link in a batch; an unused take beside a used one; a deleted key's answers.
- **Query plans.** SQLite keeps `EXPLAIN QUERY PLAN`. PostgreSQL uses `EXPLAIN (GENERIC_PLAN, FORMAT JSON)`, which takes
  a statement with its `$1` placeholders [p4], on tables filled with 50,000 or more rows and analysed. No planner
  switch is turned off. A test fails on a sequential scan, a missing index name, or a sort in a paged query.
- **PostgreSQL only:** empty database to latest, then again with nothing to do; two migrations at once; the instance
  lock; a server restart; a login role without superuser rights, made as the suite's `provision` makes it.
- **How they run.** They sit behind the feature `postgres-tests`, so a normal `cargo test` neither skips nor ignores
  them. `scripts/test/postgres.sh` starts a throwaway `postgres:18` on a free loopback port with its data in memory,
  runs them, and removes it. Each test has its own database. Without a server they fail; they never pass by being skipped.
- **Hooks and CI.** `cargo-clippy`, `cargo-doc` and `cargo-test` build with `--features cutroom-server/postgres`, the
  build we ship. The desktop hooks already build the crates without it. CI runs `scripts/test/postgres.sh` once, after
  the hooks in the same job, reusing its build. A tier `postgres` goes into `scripts/guards/tiers.toml` and
  `scripts/test/round.sh`.

## 6. Install, backup, restore

**Compose.** `docker-compose.postgres.yml` adds:

- a service `postgres`: `postgres:18.7-trixie` by digest, a named volume at `/var/lib/postgresql` (the mount point since
  18 [i1]), `cap_drop: ALL` plus the five the entrypoint needs, a read-only root, a memory limit and a health check
  over TCP
- an internal network of the two, and no host port
- the `CUTROOM_DB_*` settings, and `depends_on: service_healthy` for the app

`docker-compose.suite-db.yml` goes on top to join the suite's server. It turns `postgres` into a small client container,
as §5.1 of the suite plan describes, so `docker compose exec postgres pg_dump` works in both forms.

**The password is in `./secrets/db_password`, beside `.env`, not in the data folder.** PostgreSQL stores the password
when it first starts. A restore replaces the data folder, and would put back a password the server does not know.

**Setup.** `--database postgres|sqlite`. A new `.env` gets PostgreSQL; an existing one is never changed. Setup makes the
password file and adds the overlay.

**Backup** stays one archive. With the app stopped, `pg_dump -Fc --schema=cutroom` is written into the data folder as
`database.dump`, the folder is packed, and the dump is removed. So the database and the project files have one age. The
engine's downloaded models (`library/models`) are left out, and a restore keeps the ones the install has.

**Restore** in this order, so a failure at any step leaves the install as it was:

1. Read the whole archive and list the dump. Refuse a SQLite backup on a PostgreSQL install, and the reverse, and say
   which setting fits it.
2. Stop the app. Dump the present database as a way back.
3. In one transaction, drop the schema `cutroom` and load the dump: `pg_restore -f -` piped to
   `psql --single-transaction` with `ON_ERROR_STOP`. This needs no right to create or rename databases, so it also works
   on the shared server.
4. Swap the data folder as today. If that fails, load the dump of step 2.

`purge` keeps the volume and names it.

**A new major version** of PostgreSQL is a backup, a new volume and a restore. It gets its own release note.

## 7. Moving an existing install

`./opencutroom.sh database move`:

1. Checks free space, makes the password file, starts `postgres`. Unless an earlier run was cut off (PostgreSQL in
   `COMPOSE_FILE` and the app down), a database that holds rows is refused here, before the app is stopped.
2. Stops the app and makes a full backup.
3. Runs `cutroom database move` in a one-off container. It takes the instance lock, brings both SQLite files to the
   latest schema, runs `integrity_check` and `foreign_key_check`, and refuses a database that already has rows.
4. In **one transaction**, copies all eleven tables with the driver's binary `COPY` [d1], keeping ids, then sets the id
   counters. Zero bytes are removed and the rows named.
5. Reads every table back and compares row counts and a hash of the contents. Any difference rolls back.
6. Commits, renames the SQLite files to `*.moved`, adds the overlay to `COMPOSE_FILE` and starts the app.

- **The script's one-off containers** run tini as process 1, so that Ctrl-C ends them, and carry the label
  `opencutroom.job`. A killed script can leave one working; while one runs, the commands that touch the data refuse.
  A rerun that finds nothing left to move starts the app.
- **Cut off between commit and rename,** or between the two renames: run it again. It finds the same contents, copies
  nothing and finishes. A file that already has its new name is read under that name.
- **`cutroom database move`** exits with 0 when the database holds the data, was given it before, or there was none. Otherwise
  it says what to do on standard error and exits with 1 when nothing was moved, or with 3 when the database has the data
  or may have it (a commit without an answer, a file that could not be renamed): the app must not start on the files then. `cutroom.sqlite` is renamed last.
- **Refused, with nothing changed:** a file another program has open (it is locked for the move alone, which also writes
  its write-ahead log back into it), a damaged file, a value the database cannot hold (table, row and column are named), a
  database a server uses, a database with other rows, and a file beside an older `*.moved` of its own.
- **Id counters** go on after the highest id ever given out, so a revoked tool key's id is not used again.
- **Going back:** `./opencutroom.sh database undo-move` renames the files and drops the overlay. It first says that
  settings, jobs and takes made since the move are lost.
- A test compares the list of copied columns with both schemas, so a new column cannot be left behind.

## 8. Steps

Each is one lane. Step 1 lands alone; 2 and 4 can run side by side after it; 3 follows 2.

| Step | What | Files | Done when |
| --- | --- | --- | --- |
| 1 `store-seam`, M | no new crate: split SQL from shared code, contract suite on SQLite, zero bytes, deleted key's requests. Direction documents changed first: `00_plan.md` §4 and §5, `02_build_plan.md`, `CLAUDE.md` | `crates/cutroom-core/src/store/**`, `crates/cutroom-tools/src/{store,keys}.rs`, a parity ledger row for each moved test | every old test has its case; nothing else in the workspace changes |
| 2 `store-postgres`, L | crates, feature, `CUTROOM_DB_*`, pool, migrations, both stores, instance lock, error mapping, plan tests | `Cargo.toml`, `Cargo.lock`, `crates/cutroom-core/{Cargo.toml,migrations/postgres/,src/{config,error,postgres}.rs,src/store/postgres/}`, the same in `cutroom-tools`, `crates/cutroom-server/{Cargo.toml,src/{lib,error,assistant}.rs}`, `scripts/test/postgres.sh`, `.pre-commit-config.yaml`, `ci.yml`, `tiers.toml` | clippy passes with and without the feature; the contract cases compile for both. They first run in the wave |
| 3 `database-move`, M | `cutroom database move` | `crates/cutroom-server/src/{main,database_move}.rs`, `crates/cutroom-core/src/store/transfer/` (the copy, and the list of its tables), `crates/cutroom-tools/src/store/transfer.rs` (the list of its own) | move, rerun, refusal and rollback cases written |
| 4 `server-install`, L | overlays, setup, commands, image, entrypoint, backup, restore, docs | `docker-compose.{postgres,suite-db}.yml`, `Dockerfile`, `docker/entrypoint.sh`, `setup-opencutroom.sh`, `opencutroom.sh`, `.env.example`, `tests/shell/test_{setup,opencutroom}.sh`, `docker/entrypoint_test.sh`, `scripts/{e2e.sh,test/round.sh,test/fresh_install.sh}`, `docs-site/docs/{installation,operations,configuration,architecture}/` | shell tests pass; `docker compose config` renders every combination of overlays |

**The wave,** once, on the merged tree:

1. Both hook stages on all files.
2. `scripts/test/postgres.sh`.
3. The image, its content check and the Trivy gate, also over the `postgres` image.
4. `stack` on SQLite, so an updated old install stays proven; `e2e` on PostgreSQL, as new installs get it. The browser
   suite does not run twice.
5. `fresh` on PostgreSQL: install, backup, change a setting, restore, purge.
6. Move: an install of the last release with data, updated, moved, checked, moved back.
7. The database restarted under load: 503 answers, then recovery without an app restart. Peak connections are recorded.

An Opus review reads step 2's concurrency and step 3 before the wave. The owner's live install is moved only when the
owner asks.

## 9. Decisions, and changes to the suite plan

| Suite plan §7.1 | Here | Why |
| --- | --- | --- |
| one trait per table | an enum and a macro | a missing method fails to compile either way, without 44 async trait signatures |
| plan tests with sequential scans off | filled tables, no switch off | it tests what the planner will do, and the rule asks for realistic size |
| tables in the default schema | schema `cutroom` | restore in one transaction without extra rights |

**Decided on 2026-12-28,** by the coordinator from the suite plan the owner approved:

1. A new server install gets PostgreSQL by default. That is a second container, about 100 to 200 MB of memory by
   estimate. The desktop app and standalone installs keep SQLite.
2. It ships in the release after 0.3.0, not in 0.3.0. Steps 2 to 4 ship together.
3. The three changes to the suite plan above are accepted.

**Unverified until the wave:** the password file's rights inside the `postgres` container (its entrypoint reads the file
as root, which needs `DAC_OVERRIDE`), the client container of the suite overlay, and every timing.

## Sources

Read on 2026-12-28.

- [d1] <https://docs.rs/tokio-postgres/0.7.19/tokio_postgres/>, and its `binary_copy` module
- [d2] <https://docs.rs/deadpool-postgres/0.15.0/deadpool_postgres/>, and the source of its `config` module
- [d3] <https://docs.rs/refinery/0.10.0/refinery/>, and the source of `refinery-core` 0.10.2 (`traits/async.rs`,
  `traits/mod.rs`, `drivers/tokio_postgres.rs`)
- [p1] <https://www.postgresql.org/docs/18/view-pg-locks.html>,
  <https://www.postgresql.org/docs/18/explicit-locking.html>
- [p2] <https://www.postgresql.org/docs/18/datatype-character.html>
- [p3] <https://www.postgresql.org/docs/18/runtime-config-client.html>
- [p4] <https://www.postgresql.org/docs/18/sql-explain.html>
- [p5] <https://www.postgresql.org/docs/18/app-pgrestore.html> (restore, §6)
- [i1] <https://github.com/docker-library/docs/blob/master/postgres/README.md>, and the image's
  `18/trixie/docker-entrypoint.sh`
