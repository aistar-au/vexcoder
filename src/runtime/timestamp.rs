//! UTC timestamps for persisted state and runtime events.
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

/// Preserve signed millisecond IDs, flooring fractional milliseconds before the epoch.
pub(crate) fn unix_millis(time: SystemTime) -> i128 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i128,
        Err(e) => -(e.duration().as_nanos().div_ceil(1_000_000) as i128),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UtcTimestamp(jiff::Timestamp);

impl UtcTimestamp {
    pub fn now() -> Self {
        #[cfg(test)]
        if let Ok(now) = crate::test_support::PARITY_INPUT.try_with(|input| input.1) {
            return now;
        }
        Self(jiff::Timestamp::now())
    }

    pub fn elapsed_millis_since(self, earlier: Self) -> u64 {
        ((self.0.as_nanosecond() - earlier.0.as_nanosecond()).max(0) / 1_000_000) as u64
    }

    pub fn wire_millis(self) -> String {
        format!("{:.3}", self.0)
    }
}

impl FromStr for UtcTimestamp {
    type Err = jiff::Error;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.parse().map(Self)
    }
}

impl JsonSchema for UtcTimestamp {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        "UtcTimestamp".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type":"string","format":"date-time"})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offset_normalizes_and_milliseconds_truncate() {
        let stamp: UtcTimestamp = "2026-04-16T11:00:00.123999999+11:00".parse().unwrap();
        assert_eq!(stamp.wire_millis(), "2026-04-16T00:00:00.123Z");
        let json = serde_json::to_string(&stamp).unwrap();
        assert_eq!(json, r#""2026-04-16T00:00:00.123999999Z""#);
        assert_eq!(serde_json::from_str::<UtcTimestamp>(&json).unwrap(), stamp);
        let epoch: UtcTimestamp = "1970-01-01T00:00:00Z".parse().unwrap();
        assert_eq!(epoch.wire_millis(), "1970-01-01T00:00:00.000Z");
    }

    #[test]
    fn epoch_conversions_and_range_are_checked() {
        let before: UtcTimestamp = "1969-12-31T23:59:59.999999999Z".parse().unwrap();
        let negative = unix_millis(UNIX_EPOCH - std::time::Duration::from_micros(1));
        assert_eq!(negative, -1);
        assert!(u64::try_from(negative).is_err());
        assert_eq!(
            unix_millis(UNIX_EPOCH + std::time::Duration::from_micros(1999)),
            1
        );
        let after: UtcTimestamp = "1970-01-01T00:00:00.250Z".parse().unwrap();
        assert_eq!(after.elapsed_millis_since(before), 250);
        assert_eq!(before.elapsed_millis_since(after), 0);
        assert!("+010000-01-01T00:00:00Z".parse::<UtcTimestamp>().is_err());
        assert!("invalid".parse::<UtcTimestamp>().is_err());
    }

    #[test]
    fn envelope_uses_millisecond_utc_and_working_set_keeps_precision_inline() {
        use crate::runtime::{
            json_handoff::RuntimeEnvelopeNormalizer, task_state::WorkingSetRecord,
        };
        let envelope = RuntimeEnvelopeNormalizer::new("fixture")
            .start_pulse(1, None)
            .unwrap();
        let stamp = envelope.emitted_at.parse::<UtcTimestamp>().unwrap();
        assert_eq!(stamp.wire_millis(), envelope.emitted_at);
        let mut record = WorkingSetRecord::new("fixture");
        record.updated_at = "2026-04-16T11:00:00.123456789+11:00".parse().unwrap();
        let value = serde_json::to_value(&record).unwrap();
        assert_eq!(value["updated_at"], "2026-04-16T00:00:00.123456789Z");
        assert_eq!(
            serde_json::from_value::<WorkingSetRecord>(value).unwrap(),
            record
        );
        let schema = serde_json::to_value(schemars::schema_for!(WorkingSetRecord)).unwrap();
        assert_eq!(
            schema["properties"]["updated_at"],
            serde_json::json!({"type":"string","format":"date-time"})
        );
    }
}
