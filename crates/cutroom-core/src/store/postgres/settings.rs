//! `settings` in `PostgreSQL`.

use super::Db;
use crate::Result;

/// Reads the whole (small, fixed-size) table: one row per field of [`crate::Settings`].
const ALL: &str = "SELECT key, value FROM settings";
/// One statement takes a key once, so of a repeated one the last stands. Keys are written in order.
const UPSERT: &str = "INSERT INTO settings (key, value, updated_at) \
     SELECT DISTINCT ON (key) key, value, $3::bigint \
     FROM unnest($1::text[], $2::text[]) WITH ORDINALITY AS given (key, value, n) ORDER BY key, n DESC \
     ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at";

impl Db {
    /// Every key with its JSON.
    pub(in crate::store) async fn settings_rows(&self) -> Result<Vec<(String, String)>> {
        self.rows(ALL, &[]).await?.iter().map(|row| Ok((row.try_get(0)?, row.try_get(1)?))).collect()
    }

    /// Writes keys with their JSON, all or none.
    pub(in crate::store) async fn write_settings(&self, changes: Vec<(String, String)>, now: i64) -> Result<()> {
        let (keys, values): (Vec<_>, Vec<_>) = changes.into_iter().unzip();
        self.execute(UPSERT, &[&keys, &values, &now]).await?;
        Ok(())
    }
}

#[cfg(all(test, feature = "postgres-tests"))]
mod tests {
    use super::*;
    use crate::store::postgres::tests::plan;

    #[tokio::test]
    async fn writes_use_the_key_index() {
        // ALL reads every row on purpose: the table holds one row per settings field (a few dozen at most).
        plan(UPSERT).await.conflicts_on("settings_key_key");
    }
}
