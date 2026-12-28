//! What the store's own file holds. A column that is added to the schema is added here in the same commit; a test compares
//! the two.

use super::{Kind, Part, Table};
use crate::store::{postgres, sqlite};

use Kind::{Bytes, Flag, Integer, PublicId, Real, SmallInteger, Text};

/// The tables of `cutroom.sqlite`.
pub const PART: Part = Part {
    tables: TABLES,
    upgrade: sqlite::upgrade,
    migrations: postgres::migrations_to_run,
    history: postgres::HISTORY,
};

const TABLES: &[Table] = &[
    Table { name: "settings", columns: &[("key", Text), ("value", Text), ("updated_at", Integer)] },
    Table {
        name: "jobs",
        columns: &[
            ("public_id", PublicId),
            ("kind", Text),
            ("project", Text),
            ("state", Text),
            ("progress", Real),
            ("message", Text),
            ("input", Text),
            ("result", Text),
            ("error", Text),
            ("created_at", Integer),
            ("updated_at", Integer),
        ],
    },
    Table { name: "sessions", columns: &[("token_hash", Bytes), ("created_at", Integer), ("expires_at", Integer)] },
    // After `jobs`.
    Table {
        name: "takes",
        columns: &[
            ("public_id", PublicId),
            ("project", Text),
            ("clip", Text),
            ("media_id", Text),
            ("job_id", Integer),
            ("provider", Text),
            ("model", Text),
            ("prompt", Text),
            ("used_at", Integer),
            ("created_at", Integer),
        ],
    },
    Table {
        name: "suite_links",
        columns: &[
            ("project", Text),
            ("media_id", Text),
            ("service", Text),
            ("remote_id", Text),
            ("created_at", Integer),
            ("op_project", Text),
            ("file_name", Text),
            ("caption", Text),
            ("people", Text),
            ("place", Text),
            ("taken_local", Text),
            ("favourite", Flag),
            ("stack_id", Text),
            ("analysis", Text),
            ("read_at", Integer),
        ],
    },
    Table {
        name: "transcribe_links",
        columns: &[("project", Text), ("media_id", Text), ("file_uuid", Text), ("created_at", Integer)],
    },
    Table {
        name: "media_facts",
        columns: &[
            ("project", Text),
            ("media_id", Text),
            ("rating", SmallInteger),
            ("keywords", Text),
            ("measured", Text),
        ],
    },
    Table {
        name: "sound_analyses",
        columns: &[
            ("project", Text),
            ("media_id", Text),
            ("file_key", Text),
            ("engine_key", Text),
            ("facts", Text),
            ("created_at", Integer),
        ],
    },
    // After `sound_analyses`.
    Table {
        name: "sound_moments",
        columns: &[
            ("public_id", PublicId),
            ("analysis_id", Integer),
            ("project", Text),
            ("media_id", Text),
            ("kind", Text),
            ("label", Text),
            ("start_s", Real),
            ("end_s", Real),
            ("score", Real),
        ],
    },
];

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    /// A new column cannot be left behind. That both databases have the same columns is tested in `store::postgres`.
    #[test]
    fn every_column_of_the_store_is_moved() {
        let mut conn = Connection::open_in_memory().unwrap();
        (PART.upgrade)(&mut conn).unwrap();
        assert_eq!(PART.columns(), Part::columns_of(&conn).unwrap());
    }
}
