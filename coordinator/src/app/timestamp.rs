//! Canonical timestamp type for coordinator DB/API boundaries.
//!
//! Storage convention: SQLite-native UTC text `YYYY-MM-DD HH:MM:SS` (no timezone suffix,
//! no subsecond precision by default), matching `CURRENT_TIMESTAMP`.
//! API/WS convention: RFC 3339 UTC.

use core::fmt;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};
use sqlx::{
    Sqlite, Type,
    encode::{Encode, IsNull},
    error::BoxDynError,
    sqlite::{SqliteTypeInfo, SqliteValueRef},
};
use time::{
    OffsetDateTime, PrimitiveDateTime, UtcOffset, format_description::well_known::Rfc3339,
    macros::format_description,
};

const SQLITE_UTC_FORMAT: &[::time::format_description::BorrowedFormatItem<'_>] =
    format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");

/// A UTC timestamp stored as SQLite-native naive datetime text and serialized as RFC 3339 UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DbUtcTimestamp(PrimitiveDateTime);

impl Default for DbUtcTimestamp {
    fn default() -> Self {
        Self::from_utc(OffsetDateTime::UNIX_EPOCH)
    }
}

impl From<OffsetDateTime> for DbUtcTimestamp {
    fn from(value: OffsetDateTime) -> Self {
        Self(PrimitiveDateTime::new(
            value.to_offset(UtcOffset::UTC).date(),
            value.to_offset(UtcOffset::UTC).time(),
        ))
    }
}

impl From<PrimitiveDateTime> for DbUtcTimestamp {
    fn from(value: PrimitiveDateTime) -> Self {
        Self(value)
    }
}

impl DbUtcTimestamp {
    /// Current UTC time, truncated to whole seconds to match `CURRENT_TIMESTAMP`.
    pub(crate) fn now_utc() -> Self {
        let now = OffsetDateTime::now_utc()
            .replace_nanosecond(0)
            .expect("zero nanosecond is valid");
        Self::from_utc(now)
    }

    /// Converts a UTC offset datetime to the canonical DB representation.
    ///
    /// # Panics
    ///
    /// Panics if the value is not UTC.
    pub(crate) fn from_utc(dt: OffsetDateTime) -> Self {
        assert_eq!(dt.offset(), UtcOffset::UTC, "DbUtcTimestamp must be UTC");
        Self(PrimitiveDateTime::new(dt.date(), dt.time()))
    }

    pub(crate) const fn as_utc(self) -> OffsetDateTime {
        self.0.assume_utc()
    }

    fn format_sqlite(self) -> String {
        self.0
            .format(SQLITE_UTC_FORMAT)
            .expect("formatting DbUtcTimestamp should not fail")
    }
}

impl fmt::Display for DbUtcTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_sqlite())
    }
}

impl Type<Sqlite> for DbUtcTimestamp {
    fn type_info() -> SqliteTypeInfo {
        <PrimitiveDateTime as Type<Sqlite>>::type_info()
    }

    fn compatible(ty: &SqliteTypeInfo) -> bool {
        <PrimitiveDateTime as Type<Sqlite>>::compatible(ty)
    }
}

impl Encode<'_, Sqlite> for DbUtcTimestamp {
    fn encode_by_ref(
        &self,
        buf: &mut <Sqlite as sqlx::Database>::ArgumentBuffer,
    ) -> Result<IsNull, BoxDynError> {
        <String as Encode<Sqlite>>::encode_by_ref(&self.format_sqlite(), buf)
    }
}

impl<'sql_value> sqlx::Decode<'sql_value, Sqlite> for DbUtcTimestamp {
    fn decode(value: SqliteValueRef<'sql_value>) -> Result<Self, BoxDynError> {
        // Canonical storage is SQLite-native UTC naive datetime (`YYYY-MM-DD HH:MM:SS`).
        // Migrations normalize legacy RFC3339 rows before normal reads.
        let dt = <PrimitiveDateTime as sqlx::Decode<Sqlite>>::decode(value)?;
        Ok(Self(dt))
    }
}

impl Serialize for DbUtcTimestamp {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let s = self
            .as_utc()
            .format(&Rfc3339)
            .map_err(ser::Error::custom)?;
        serializer.serialize_str(&s)
    }
}

impl<'de> Deserialize<'de> for DbUtcTimestamp {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        let dt = OffsetDateTime::parse(&s, &Rfc3339).map_err(de::Error::custom)?;
        if dt.offset() != UtcOffset::UTC {
            return Err(de::Error::custom("expected UTC RFC3339 timestamp"));
        }
        Ok(Self::from_utc(dt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_is_second_precision_utc() {
        let ts = DbUtcTimestamp::now_utc();
        assert_eq!(ts.as_utc().nanosecond(), 0);
        assert_eq!(ts.as_utc().offset(), UtcOffset::UTC);
    }

    #[test]
    fn sqlite_format_matches_current_timestamp_shape() {
        let ts = DbUtcTimestamp::from_utc(OffsetDateTime::from_unix_timestamp(0).unwrap());
        assert_eq!(ts.format_sqlite(), "1970-01-01 00:00:00");
    }

    #[test]
    fn serde_round_trip_is_rfc3339_utc() {
        let ts = DbUtcTimestamp::from_utc(OffsetDateTime::from_unix_timestamp(0).unwrap());
        let json = serde_json::to_string(&ts).unwrap();
        assert_eq!(json, "\"1970-01-01T00:00:00Z\"");
        let parsed: DbUtcTimestamp = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, ts);
    }
}
