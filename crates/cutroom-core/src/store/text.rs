//! The character with code zero. `PostgreSQL`'s `text` cannot hold it
//! (<https://www.postgresql.org/docs/18/datatype-character.html>), so no store takes it: every database answers alike,
//! and a store can move from one to another.

use crate::{Error, Result};

/// Refuses an id that holds a zero character: without it, it would be another id.
///
/// # Errors
/// [`Error::Invalid`].
pub(super) fn check_ids<'a>(ids: impl IntoIterator<Item = &'a String>) -> Result<()> {
    if ids.into_iter().any(|id| id.contains('\0')) {
        return Err(Error::Invalid("an id cannot hold a zero character".into()));
    }
    Ok(())
}

/// Text for a person, without zero characters.
pub(super) fn clean(mut text: String) -> String {
    text.retain(|c| c != '\0');
    text
}

/// [`clean`] for text that may be missing.
pub(super) fn clean_some(text: Option<String>) -> Option<String> {
    text.map(clean)
}
