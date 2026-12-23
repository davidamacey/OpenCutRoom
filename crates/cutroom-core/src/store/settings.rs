//! The `settings` table: one row per setting, the value as JSON. The typed view is [`crate::Settings`].

use std::collections::BTreeMap;

use rusqlite::params;

use super::Store;
use crate::{Result, now_ms};

/// Reads the whole (small, fixed-size) table: one row per field of [`crate::Settings`].
pub(crate) const ALL: &str = "SELECT key, value FROM settings";
pub(crate) const UPSERT: &str = "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3) \
     ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at";

impl Store {
    /// Every stored setting, by key.
    ///
    /// # Errors
    /// [`crate::Error::Db`] or [`crate::Error::Json`].
    pub async fn settings_rows(&self) -> Result<BTreeMap<String, serde_json::Value>> {
        self.run(|c| {
            let rows = c
                .prepare_cached(ALL)?
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows.into_iter().map(|(k, v)| Ok((k, serde_json::from_str(&v)?))).collect()
        })
        .await
    }

    /// Writes changed settings in one transaction. A JSON `null` is stored as such: it clears a value, including one
    /// first set from the environment.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn write_settings(&self, changes: Vec<(String, serde_json::Value)>) -> Result<()> {
        self.run(move |c| {
            let tx = c.transaction()?;
            let now = now_ms();
            for (key, value) in changes {
                tx.execute(UPSERT, params![key, serde_json::to_string(&value)?, now])?;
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
    use crate::store::{query_plan, test_support};

    #[test]
    fn writes_use_the_key_index() {
        let conn = test_support::connection();
        // An upsert has no plan lines of its own: preparing it fails unless a unique index backs `ON CONFLICT (key)`.
        let plan = query_plan(&conn, UPSERT);
        assert!(!plan.iter().any(|l| l.starts_with("SCAN")), "{plan:?}");
        let plan = query_plan(&conn, "UPDATE settings SET value = ?2 WHERE key = ?1");
        assert!(plan.iter().any(|l| l.contains("sqlite_autoindex_settings_1")), "{plan:?}");
        // ALL reads every row on purpose: the table holds one row per settings field (a few dozen at most).
        assert!(query_plan(&conn, ALL).iter().any(|l| l.starts_with("SCAN settings")));
    }

    #[tokio::test]
    async fn upsert_and_clear() {
        let (store, _dir) = test_support::store().await;
        store.write_settings(vec![("a".into(), 1.into()), ("b".into(), "x".into())]).await.unwrap();
        store.write_settings(vec![("a".into(), 2.into()), ("b".into(), serde_json::Value::Null)]).await.unwrap();
        let rows = store.settings_rows().await.unwrap();
        assert_eq!(rows.get("a"), Some(&serde_json::json!(2)));
        assert_eq!(rows.get("b"), Some(&serde_json::Value::Null));
    }
}
