//! Keyset paging: a list answer is `{items, next_cursor}`; the cursor is the public id of the last item, never an
//! integer key or an offset.

use uuid::Uuid;

use crate::{Error, Result};

/// Smallest and largest page size, and the default (plan §3).
pub const LIMIT_MIN: u32 = 1;
/// Largest page size.
pub const LIMIT_MAX: u32 = 200;
/// Page size when none is asked for.
pub const LIMIT_DEFAULT: u32 = 50;

/// A validated page request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRequest {
    /// Public id of the last item of the previous page.
    pub cursor: Option<String>,
    /// Items per page, within [`LIMIT_MIN`]..=[`LIMIT_MAX`].
    pub limit: u32,
}

impl PageRequest {
    /// Checks a request's `cursor` and `limit`.
    ///
    /// # Errors
    /// [`Error::Invalid`] when `limit` is outside 1–200.
    pub fn new(cursor: Option<String>, limit: Option<u32>) -> Result<Self> {
        let limit = limit.unwrap_or(LIMIT_DEFAULT);
        if !(LIMIT_MIN..=LIMIT_MAX).contains(&limit) {
            return Err(Error::Invalid(format!("limit must be {LIMIT_MIN} to {LIMIT_MAX}")));
        }
        Ok(Self { cursor: cursor.filter(|c| !c.is_empty()), limit })
    }

    /// The first page with the default size.
    #[must_use]
    pub fn first() -> Self {
        Self { cursor: None, limit: LIMIT_DEFAULT }
    }

    /// The public id in the cursor.
    ///
    /// # Errors
    /// [`Error::Invalid`] with `unknown` for a cursor that is no public id.
    pub(crate) fn after(&self, unknown: &'static str) -> Result<Option<Uuid>> {
        let parse = |c: &String| Uuid::parse_str(c).map_err(|_| Error::Invalid(unknown.into()));
        self.cursor.as_ref().map(parse).transpose()
    }

    /// The SQL `LIMIT`: one more than asked, to learn whether another page follows.
    #[must_use]
    pub fn fetch(&self) -> i64 {
        i64::from(self.limit) + 1
    }
}

/// One page of a list.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Page<T> {
    /// The items, newest first unless the route says otherwise.
    pub items: Vec<T>,
    /// Pass back as `cursor` for the next page; `None` on the last page.
    pub next_cursor: Option<String>,
}

impl<T> Page<T> {
    /// Builds a page from up to `limit + 1` rows; `cursor_of` gives an item's public id.
    #[must_use]
    pub fn from_rows(mut rows: Vec<T>, request: &PageRequest, cursor_of: impl Fn(&T) -> String) -> Self {
        let limit = usize::try_from(request.limit).unwrap_or(usize::MAX);
        let more = rows.len() > limit;
        rows.truncate(limit);
        let next_cursor = if more { rows.last().map(cursor_of) } else { None };
        Self { items: rows, next_cursor }
    }

    /// Maps the items, keeping the cursor.
    pub fn map<U>(self, f: impl FnMut(T) -> U) -> Page<U> {
        Page { items: self.items.into_iter().map(f).collect(), next_cursor: self.next_cursor }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_is_bounded() {
        assert!(PageRequest::new(None, Some(0)).is_err());
        assert!(PageRequest::new(None, Some(201)).is_err());
        assert_eq!(PageRequest::new(Some(String::new()), None).unwrap(), PageRequest::first());
    }

    #[test]
    fn next_cursor_only_when_more_rows() {
        let req = PageRequest::new(None, Some(2)).unwrap();
        let page = Page::from_rows(vec![1, 2, 3], &req, ToString::to_string);
        assert_eq!(page.items, vec![1, 2]);
        assert_eq!(page.next_cursor.as_deref(), Some("2"));
        let last = Page::from_rows(vec![1, 2], &req, ToString::to_string);
        assert_eq!(last.next_cursor, None);
    }
}
