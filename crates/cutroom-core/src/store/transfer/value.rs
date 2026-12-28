//! One value on its way: read from `SQLite`, written to `PostgreSQL`, read back, and hashed on both sides.

use rusqlite::types::ValueRef;
use sha2::{Digest, Sha256};
use tokio_postgres::binary_copy::BinaryCopyOutRow;
use tokio_postgres::types::{ToSql, Type};
use uuid::Uuid;

/// What a column holds. Any of them may be empty where the schema says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `INTEGER` and `bigint`.
    Integer,
    /// `INTEGER` and `smallint`.
    SmallInteger,
    /// `REAL` and `double precision`.
    Real,
    /// `TEXT` and `text`. A zero character is left out: `PostgreSQL` cannot hold one.
    Text,
    /// `BLOB` and `bytea`.
    Bytes,
    /// 0 or 1, and `boolean`.
    Flag,
    /// A UUID as `TEXT`, and `uuid`.
    PublicId,
}

impl Kind {
    pub(super) fn sql_type(self) -> Type {
        match self {
            Self::Integer => Type::INT8,
            Self::SmallInteger => Type::INT2,
            Self::Real => Type::FLOAT8,
            Self::Text => Type::TEXT,
            Self::Bytes => Type::BYTEA,
            Self::Flag => Type::BOOL,
            Self::PublicId => Type::UUID,
        }
    }
}

#[derive(Debug)]
pub(super) enum Value {
    Integer(Option<i64>),
    SmallInteger(Option<i16>),
    Real(Option<f64>),
    Text(Option<String>),
    Bytes(Option<Vec<u8>>),
    Flag(Option<bool>),
    PublicId(Option<Uuid>),
}

impl Value {
    /// Reads a column of an `SQLite` row; `cleaned` is set when a zero character was left out.
    ///
    /// # Errors
    /// What is wrong with a value that is not of the column's kind.
    pub(super) fn of_sqlite(kind: Kind, value: ValueRef<'_>, cleaned: &mut bool) -> Result<Self, &'static str> {
        Ok(match (kind, value) {
            (Kind::Integer, ValueRef::Null) => Self::Integer(None),
            (Kind::Integer, ValueRef::Integer(n)) => Self::Integer(Some(n)),
            (Kind::SmallInteger, ValueRef::Null) => Self::SmallInteger(None),
            (Kind::SmallInteger, ValueRef::Integer(n)) => {
                Self::SmallInteger(Some(n.try_into().map_err(|_| "is too large a number")?))
            }
            (Kind::Real, ValueRef::Null) => Self::Real(None),
            (Kind::Real, ValueRef::Real(x)) => Self::Real(Some(x)),
            (Kind::Text, ValueRef::Null) => Self::Text(None),
            (Kind::Text, ValueRef::Text(bytes)) => {
                let mut text = std::str::from_utf8(bytes).map_err(|_| "is not valid text")?.to_owned();
                if text.contains('\0') {
                    text.retain(|c| c != '\0');
                    *cleaned = true;
                }
                Self::Text(Some(text))
            }
            (Kind::Bytes, ValueRef::Null) => Self::Bytes(None),
            (Kind::Bytes, ValueRef::Blob(bytes)) => Self::Bytes(Some(bytes.to_vec())),
            (Kind::Flag, ValueRef::Null) => Self::Flag(None),
            (Kind::Flag, ValueRef::Integer(0)) => Self::Flag(Some(false)),
            (Kind::Flag, ValueRef::Integer(1)) => Self::Flag(Some(true)),
            (Kind::PublicId, ValueRef::Null) => Self::PublicId(None),
            (Kind::PublicId, ValueRef::Text(bytes)) => {
                Self::PublicId(Some(Uuid::try_parse_ascii(bytes).map_err(|_| "is not a UUID")?))
            }
            _ => return Err("is not of the kind this column holds"),
        })
    }

    pub(super) fn of_postgres(
        kind: Kind,
        row: &BinaryCopyOutRow,
        column: usize,
    ) -> Result<Self, tokio_postgres::Error> {
        Ok(match kind {
            Kind::Integer => Self::Integer(row.try_get(column)?),
            Kind::SmallInteger => Self::SmallInteger(row.try_get(column)?),
            Kind::Real => Self::Real(row.try_get(column)?),
            Kind::Text => Self::Text(row.try_get(column)?),
            Kind::Bytes => Self::Bytes(row.try_get(column)?),
            Kind::Flag => Self::Flag(row.try_get(column)?),
            Kind::PublicId => Self::PublicId(row.try_get(column)?),
        })
    }

    pub(super) fn to_sql(&self) -> &(dyn ToSql + Sync) {
        match self {
            Self::Integer(v) => v,
            Self::SmallInteger(v) => v,
            Self::Real(v) => v,
            Self::Text(v) => v,
            Self::Bytes(v) => v,
            Self::Flag(v) => v,
            Self::PublicId(v) => v,
        }
    }

    /// Roughly the memory it takes.
    pub(super) fn size(&self) -> usize {
        let held = match self {
            Self::Text(Some(text)) => text.len(),
            Self::Bytes(Some(bytes)) => bytes.len(),
            _ => 0,
        };
        size_of::<Self>() + held
    }

    fn hash_into(&self, hash: &mut Sha256) {
        match self {
            Self::Integer(v) => field(hash, v.map(i64::to_le_bytes)),
            Self::SmallInteger(v) => field(hash, v.map(i16::to_le_bytes)),
            // To the bit.
            Self::Real(v) => field(hash, v.map(f64::to_le_bytes)),
            Self::Text(v) => field(hash, v.as_ref()),
            Self::Bytes(v) => field(hash, v.as_ref()),
            Self::Flag(v) => field(hash, v.map(|v| [u8::from(v)])),
            Self::PublicId(v) => field(hash, v.map(Uuid::into_bytes)),
        }
    }
}

/// A value with its length before it, so that two fields never read as one, and an empty one is not a missing one.
fn field(hash: &mut Sha256, value: Option<impl AsRef<[u8]>>) {
    let Some(value) = value else { return hash.update([0]) };
    let bytes = value.as_ref();
    hash.update([1]);
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

/// The number of rows of a table and a hash of all they hold, in the order of their keys.
#[derive(Default)]
pub(super) struct Digested {
    rows: u64,
    hash: Sha256,
}

impl Digested {
    pub(super) fn add(&mut self, row: &[Value]) {
        self.rows += 1;
        for value in row {
            value.hash_into(&mut self.hash);
        }
    }

    pub(super) fn finish(self) -> Contents {
        Contents { rows: self.rows, hash: self.hash.finalize().into() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Contents {
    pub(super) rows: u64,
    hash: [u8; 32],
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(row: &[Value]) -> Contents {
        let mut digested = Digested::default();
        digested.add(row);
        digested.finish()
    }

    fn text(text: &str) -> Value {
        Value::Text(Some(text.into()))
    }

    #[test]
    fn rows_that_differ_have_different_hashes() {
        let rows = [
            vec![text("ab"), text("c")],
            vec![text("a"), text("bc")],
            vec![text(""), text("abc")],
            vec![Value::Text(None), text("abc")],
            vec![Value::Real(Some(0.0)), text("")],
            vec![Value::Real(Some(-0.0)), text("")],
        ];
        for (i, one) in rows.iter().enumerate() {
            for (j, other) in rows.iter().enumerate() {
                assert_eq!(hash(one) == hash(other), i == j, "{one:?} {other:?}");
            }
        }
    }

    #[test]
    fn a_value_that_would_change_on_the_way_is_refused() {
        let read = |kind, value| Value::of_sqlite(kind, value, &mut false).map(|_| ()).unwrap_err();
        read(Kind::SmallInteger, ValueRef::Integer(70_000));
        read(Kind::Flag, ValueRef::Integer(2));
        read(Kind::Text, ValueRef::Text(b"\xff"));
        read(Kind::Text, ValueRef::Blob(b"a"));
        read(Kind::PublicId, ValueRef::Text(b"job-1"));
    }

    #[test]
    fn a_zero_character_is_left_out_and_said() {
        let mut cleaned = false;
        let kept = Value::of_sqlite(Kind::Text, ValueRef::Text(b"kept"), &mut cleaned).unwrap();
        assert!(matches!(kept, Value::Text(Some(t)) if t == "kept") && !cleaned);
        let kept = Value::of_sqlite(Kind::Text, ValueRef::Text(b"a\0b"), &mut cleaned).unwrap();
        assert!(matches!(kept, Value::Text(Some(t)) if t == "ab") && cleaned);
    }
}
