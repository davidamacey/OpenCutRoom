//! `settings` in `SQLite`.

use rusqlite::params;

use super::Db;
use crate::Result;

/// Reads the whole (small, fixed-size) table: one row per field of [`crate::Settings`].
const ALL: &str = "SELECT key, value FROM settings";
const UPSERT: &str = "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3) \
     ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at";

impl Db {
    /// Every key with its JSON.
    pub(in crate::store) async fn settings_rows(&self) -> Result<Vec<(String, String)>> {
        self.run(|c| {
            let rows = c
                .prepare_cached(ALL)?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
        .await
    }

    /// Writes keys with their JSON in one transaction.
    pub(in crate::store) async fn write_settings(&self, changes: Vec<(String, String)>, now: i64) -> Result<()> {
        self.run(move |c| {
            let tx = c.transaction()?;
            for (key, value) in changes {
                tx.execute(UPSERT, params![key, value, now])?;
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sqlite::{connection, query_plan};

    #[test]
    fn writes_use_the_key_index() {
        let conn = connection();
        // An upsert has no plan lines of its own: preparing it fails unless a unique index backs `ON CONFLICT (key)`.
        let plan = query_plan(&conn, UPSERT);
        assert!(!plan.iter().any(|l| l.starts_with("SCAN")), "{plan:?}");
        let plan = query_plan(&conn, "UPDATE settings SET value = ?2 WHERE key = ?1");
        assert!(plan.iter().any(|l| l.contains("sqlite_autoindex_settings_1")), "{plan:?}");
        // ALL reads every row on purpose: the table holds one row per settings field (a few dozen at most).
        assert!(query_plan(&conn, ALL).iter().any(|l| l.starts_with("SCAN settings")));
    }
}
