//! What the key file holds, for the move to `PostgreSQL` (`cutroom_core::store::transfer`). A column that is added to the
//! schema is added here in the same commit; a test compares the two.

use cutroom_core::store::transfer::Kind::{Bytes, Integer, PublicId, Text};
use cutroom_core::store::transfer::{Part, Table};

use super::{postgres, sqlite};

/// The tables of `tool_keys.sqlite`.
pub const PART: Part = Part {
    tables: TABLES,
    upgrade: sqlite::upgrade,
    migrations: postgres::migrations_to_run,
    history: postgres::HISTORY,
};

const TABLES: &[Table] = &[
    Table {
        name: "tool_keys",
        columns: &[
            ("public_id", PublicId),
            ("name", Text),
            ("scope", Text),
            ("key_hash", Bytes),
            ("hint", Text),
            ("created_at", Integer),
            ("last_used_at", Integer),
        ],
    },
    // After `tool_keys`.
    Table {
        name: "tool_requests",
        columns: &[
            ("key_id", Integer),
            ("request_id", Text),
            ("args_hash", Bytes),
            ("answer", Text),
            ("created_at", Integer),
        ],
    },
];

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    /// A new column cannot be left behind. That both databases have the same columns is tested in `store::postgres`.
    #[test]
    fn every_column_of_the_keys_is_moved() {
        let mut conn = Connection::open_in_memory().unwrap();
        (PART.upgrade)(&mut conn).unwrap();
        assert_eq!(PART.columns(), Part::columns_of(&conn).unwrap());
    }
}
