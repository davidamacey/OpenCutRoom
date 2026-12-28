//! The `settings` table: one row per setting, the value as JSON. The typed view is [`crate::Settings`].

use std::collections::BTreeMap;

use super::Store;
use super::text::check_ids;
use crate::{Result, now_ms};

impl Store {
    /// Every stored setting, by key.
    ///
    /// # Errors
    /// [`crate::Error::Db`] or [`crate::Error::Json`].
    pub async fn settings_rows(&self) -> Result<BTreeMap<String, serde_json::Value>> {
        let rows = on_backend!(self, db => db.settings_rows())?;
        rows.into_iter().map(|(k, v)| Ok((k, serde_json::from_str(&v)?))).collect()
    }

    /// Writes changed settings in one transaction. A JSON `null` is stored as such: it clears a value, including one
    /// first set from the environment.
    ///
    /// # Errors
    /// [`crate::Error::Db`].
    pub async fn write_settings(&self, changes: Vec<(String, serde_json::Value)>) -> Result<()> {
        check_ids(changes.iter().map(|(key, _)| key))?;
        let changes = changes.into_iter().map(|(key, value)| Ok((key, serde_json::to_string(&value)?)));
        let changes = changes.collect::<Result<Vec<_>>>()?;
        on_backend!(self, db => db.write_settings(changes, now_ms()))
    }
}
