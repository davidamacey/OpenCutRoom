//! What tests on a real `PostgreSQL` server share: a database of their own, and the plan of a statement.
//! `scripts/test/postgres.sh` starts the server and names it in `TEST_POSTGRES_PORT` and `TEST_POSTGRES_PASSWORD`; without
//! them these tests fail.

use std::path::PathBuf;

use serde_json::Value;

use super::{Database, MIGRATION, REQUEST, Session};
use crate::{Config, DatabaseConfig, Error, Result, Secret};

fn variable(name: &str) -> Result<String> {
    std::env::var(name).map_err(|_| Error::Config(format!("{name} is not set; run scripts/test/postgres.sh")))
}

/// The test server's database `name`, as `user`.
fn login(name: &str, user: &str, password: String) -> Result<DatabaseConfig> {
    let port = variable("TEST_POSTGRES_PORT")?;
    Ok(DatabaseConfig {
        host: "127.0.0.1".into(),
        port: port.parse().map_err(|_| Error::Config(format!("TEST_POSTGRES_PORT is not a port: {port}")))?,
        name: name.into(),
        user: user.into(),
        password_file: PathBuf::new(),
        password: Secret::new(password),
    })
}

/// The server's superuser, in the database `name`.
fn superuser(name: &str) -> Result<DatabaseConfig> {
    login(name, "postgres", variable("TEST_POSTGRES_PASSWORD")?)
}

/// An empty database of its own, owned by a role without any right beside it: what the suite's `provision` makes for an
/// app. It goes with the throwaway server.
///
/// # Errors
/// When no test server is named or it cannot be reached.
pub async fn database() -> Result<DatabaseConfig> {
    let name = format!("cutroom_test_{}", uuid::Uuid::new_v4().simple());
    let password = uuid::Uuid::new_v4().simple().to_string();
    let admin = Session::open(&superuser("postgres")?, REQUEST).await?;
    // Neither statement takes `$1`; both values are only hexadecimal digits here.
    for statement in [
        format!(
            "CREATE ROLE {name} LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS CONNECTION LIMIT 40 \
             PASSWORD '{password}'"
        ),
        format!("CREATE DATABASE {name} OWNER {name} TEMPLATE template0"),
        format!("REVOKE ALL ON DATABASE {name} FROM PUBLIC"),
        format!("GRANT CONNECT, TEMPORARY ON DATABASE {name} TO {name}"),
    ] {
        admin.client.batch_execute(&statement).await?;
    }
    admin.close().await;
    login(&name, &name, password)
}

/// The configuration of an install in a [`database`] of its own.
///
/// # Errors
/// As [`database`].
pub async fn config() -> Result<Config> {
    let mut config = Config::from_lookup(|key| match key {
        "CUTROOM_ACCESS_TOKEN" => Some("test".into()),
        // Never made: no `SQLite` file is in it, so nothing is left to move.
        "CUTROOM_DATA" => Some("/nonexistent/cutroom-test".into()),
        _ => None,
    })?;
    config.database = Some(database().await?);
    Ok(config)
}

/// Runs each statement by itself, without the time limits of a request: filling a table, or `VACUUM`, which refuses to
/// run beside another.
///
/// # Errors
/// When a statement fails.
pub async fn fill(database: &DatabaseConfig, statements: &[&str]) -> Result<()> {
    let session = Session::open(database, MIGRATION).await?;
    for statement in statements {
        session.client.batch_execute(statement).await?;
    }
    session.close().await;
    Ok(())
}

/// Every column of the schema `cutroom` but those of the history of its migrations and of `instance`, as `table.column`, with whether it may be
/// empty. A primary key is left out: `SQLite` does not say that it cannot be empty.
///
/// # Errors
/// When the database cannot be asked.
pub async fn columns(database: &Database) -> Result<Vec<(String, bool)>> {
    let columns = "SELECT (table_name || '.' || column_name)::text COLLATE \"C\", is_nullable = 'YES' \
                   FROM information_schema.columns WHERE table_schema = 'cutroom' \
                   AND table_name NOT LIKE '%schema_history' AND table_name <> 'instance' \
                   AND column_name <> 'id' ORDER BY 1";
    database.rows(columns, &[]).await?.iter().map(|row| Ok((row.try_get(0)?, row.try_get(1)?))).collect()
}

/// Ends every session in a database but the caller's, as a restart of the server would.
///
/// # Errors
/// When the server cannot be reached.
pub async fn end_sessions(database: &DatabaseConfig) -> Result<()> {
    let admin = Session::open(&superuser("postgres")?, REQUEST).await?;
    let ending = "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = $1";
    admin.client.query(ending, &[&database.name]).await?;
    admin.close().await;
    Ok(())
}

/// The plan `PostgreSQL` makes for a statement whatever its values are, on the tables as they are filled.
#[derive(Debug)]
pub struct Plan {
    nodes: Vec<Value>,
}

impl Plan {
    /// Reads the plan.
    ///
    /// # Errors
    /// When the statement cannot be planned.
    ///
    /// # Panics
    /// When it reads a whole table row by row.
    pub async fn of(database: &Database, sql: &str) -> Result<Self> {
        // As a simple query: a prepared one would want values for `$1`
        // (<https://www.postgresql.org/docs/18/sql-explain.html>).
        let explain = format!("EXPLAIN (GENERIC_PLAN, FORMAT JSON) {sql}");
        let lines = database.client().await?.simple_query(&explain).await?;
        let text = lines.iter().find_map(|line| match line {
            tokio_postgres::SimpleQueryMessage::Row(row) => row.get(0),
            _ => None,
        });
        let answer: Value = serde_json::from_str(text.unwrap_or_default())?;
        let mut nodes = Vec::new();
        collect(&answer[0]["Plan"], &mut nodes);
        let plan = Self { nodes };
        assert!(!plan.nodes.is_empty(), "no plan was answered for {sql}");
        assert!(!plan.has("Node Type", "Seq Scan"), "{sql} reads a whole table: {plan:#?}");
        Ok(plan)
    }

    /// The statement finds rows by each of `indexes`.
    ///
    /// # Panics
    /// When it does not.
    pub fn uses(&self, indexes: &[&str]) {
        for index in indexes {
            assert!(self.has("Index Name", index), "does not use {index}: {self:#?}");
        }
    }

    /// The statement finds rows by each of `indexes`, in the order it answers them.
    ///
    /// # Panics
    /// When it does not, or sorts them after they were read.
    pub fn uses_unsorted(&self, indexes: &[&str]) {
        self.uses(indexes);
        let sorts = self.has("Node Type", "Sort") || self.has("Node Type", "Incremental Sort");
        assert!(!sorts, "sorts: {self:#?}");
    }

    /// The statement finds the row it replaces by `index`.
    ///
    /// # Panics
    /// When it does not.
    pub fn conflicts_on(&self, index: &str) {
        let on =
            |node: &Value| node["Conflict Arbiter Indexes"].as_array().is_some_and(|all| all.contains(&index.into()));
        assert!(self.nodes.iter().any(on), "does not replace by {index}: {self:#?}");
    }

    fn has(&self, key: &str, value: &str) -> bool {
        self.nodes.iter().any(|node| node[key] == value)
    }
}

/// A node and all below it, each without its children.
fn collect(node: &Value, into: &mut Vec<Value>) {
    let Some(fields) = node.as_object() else { return };
    let mut own = fields.clone();
    let below = own.remove("Plans");
    into.push(Value::Object(own));
    for child in below.iter().filter_map(Value::as_array).flatten() {
        collect(child, into);
    }
}
