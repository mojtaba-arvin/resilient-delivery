use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;

const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

fn deserialize_optional_non_null<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptStatus {
    Queued,
    Attempted,
    Accepted,
    Delivered,
    Failed,
    Expired,
}

impl ReceiptStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Attempted => "attempted",
            Self::Accepted => "accepted",
            Self::Delivered => "delivered",
            Self::Failed => "failed",
            Self::Expired => "expired",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Delivered | Self::Failed | Self::Expired)
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FailureCategory {
    Transport,
    Authentication,
    Authorization,
    Validation,
    Throttling,
    Storage,
    Consumer,
    Expiry,
    Unknown,
}

impl FailureCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Transport => "transport",
            Self::Authentication => "authentication",
            Self::Authorization => "authorization",
            Self::Validation => "validation",
            Self::Throttling => "throttling",
            Self::Storage => "storage",
            Self::Consumer => "consumer",
            Self::Expiry => "expiry",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReceiptFailure {
    pub category: FailureCategory,
    pub code: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OperationReceipt {
    pub schema_version: u8,
    pub revision: u64,
    pub operation_id: String,
    pub tenant_id: String,
    pub producer_id: String,
    pub consumer_id: String,
    pub destination_ref: String,
    pub status: ReceiptStatus,
    pub created_at: String,
    pub updated_at: String,
    pub expires_at: String,
    pub attempt_count: u64,
    pub retry_count: u64,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub correlation_id: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub traceparent: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub tracestate: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_optional_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub failure: Option<ReceiptFailure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptUpdateOutcome {
    Inserted,
    Updated,
    Duplicate,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiptError {
    Invalid(String),
    TenantMismatch,
    Conflict,
    OutOfOrder,
}

impl fmt::Display for ReceiptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => write!(formatter, "invalid operation receipt: {reason}"),
            Self::TenantMismatch => {
                formatter.write_str("receipt tenant does not match authenticated tenant")
            }
            Self::Conflict => {
                formatter.write_str("operation receipt update conflicts with the current revision")
            }
            Self::OutOfOrder => {
                formatter.write_str("operation receipt revision is not the next expected revision")
            }
        }
    }
}

impl std::error::Error for ReceiptError {}

fn valid_identifier(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 128
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._:-".contains(byte))
}

pub fn validate_correlation_id(value: &str) -> Result<(), ReceiptError> {
    if valid_identifier(value) {
        Ok(())
    } else {
        Err(ReceiptError::Invalid(
            "correlation_id is invalid".to_owned(),
        ))
    }
}

fn valid_tenant_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 128
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(byte))
}

fn valid_failure_code(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_uppercase()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || *byte == b'_')
}

fn valid_traceparent(value: &str) -> bool {
    let parts = value.split('-').collect::<Vec<_>>();
    parts.len() == 4
        && parts[0] == "00"
        && parts[1].len() == 32
        && parts[2].len() == 16
        && parts[3].len() == 2
        && parts[3]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && parts[1] != "00000000000000000000000000000000"
        && parts[2] != "0000000000000000"
        && parts[1]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && parts[2]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_tracestate(value: &str) -> bool {
    if value.len() > 512 || !value.is_ascii() {
        return false;
    }
    if value.is_empty() {
        return true;
    }
    let members = value.split(',').collect::<Vec<_>>();
    if members.len() > 32 {
        return false;
    }
    let mut keys = Vec::new();
    for raw in members {
        let member = raw.trim_matches(|character| character == ' ' || character == '\t');
        if member.is_empty() {
            continue;
        }
        let mut parts = member.split('=');
        let Some(key) = parts.next() else {
            return false;
        };
        let Some(entry_value) = parts.next() else {
            return false;
        };
        if parts.next().is_some()
            || key.is_empty()
            || key.len() > 256
            || entry_value.is_empty()
            || entry_value.len() > 256
        {
            return false;
        }
        let key_bytes = key.as_bytes();
        if !(key_bytes[0].is_ascii_lowercase() || key_bytes[0].is_ascii_digit())
            || !key_bytes.iter().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_*/@-".contains(byte)
            })
            || keys.contains(&key)
        {
            return false;
        }
        keys.push(key);
        let value_bytes = entry_value.as_bytes();
        if value_bytes.iter().enumerate().any(|(index, byte)| {
            let allowed = (0x20..=0x2b).contains(byte)
                || (0x2d..=0x3c).contains(byte)
                || (0x3e..=0x7e).contains(byte);
            !allowed || (index + 1 == value_bytes.len() && *byte == 0x20)
        }) {
            return false;
        }
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceContext {
    pub traceparent: String,
    pub tracestate: Option<String>,
}

impl TraceContext {
    pub fn validate(&self) -> Result<(), ReceiptError> {
        parse_trace_context(Some(&self.traceparent), self.tracestate.as_deref()).map(|_| ())
    }
}

pub fn parse_trace_context(
    traceparent: Option<&str>,
    tracestate: Option<&str>,
) -> Result<Option<TraceContext>, ReceiptError> {
    match (traceparent, tracestate) {
        (None, None) => Ok(None),
        (None, Some(_)) => Err(ReceiptError::Invalid(
            "tracestate requires traceparent".to_owned(),
        )),
        (Some(parent), state) => {
            if !valid_traceparent(parent) {
                return Err(ReceiptError::Invalid("traceparent is invalid".to_owned()));
            }
            if state.is_some_and(|value| !valid_tracestate(value)) {
                return Err(ReceiptError::Invalid("tracestate is invalid".to_owned()));
            }
            Ok(Some(TraceContext {
                traceparent: parent.to_owned(),
                tracestate: state.map(str::to_owned),
            }))
        }
    }
}


fn parse_decimal(bytes: &[u8]) -> Option<u32> {
    bytes.iter().try_fold(0_u32, |value, byte| {
        if !byte.is_ascii_digit() {
            return None;
        }
        value.checked_mul(10)?.checked_add(u32::from(*byte - b'0'))
    })
}

fn is_leap_year(year: u32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year - if month <= 2 { 1 } else { 0 };
    let era = (if year >= 0 { year } else { year - 399 }) / 400;
    let year_of_era = year - era * 400;
    let adjusted_month = i64::from(month) + (if month > 2 { -3 } else { 9 });
    let day_of_year = (153 * adjusted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn parse_timestamp(value: &str, field: &str) -> Result<i128, ReceiptError> {
    const FRACTION_SCALE: i128 = 1_000_000_000_000_000_000;
    let bytes = value.as_bytes();
    let invalid = || {
        ReceiptError::Invalid(format!(
            "{field} must be an RFC 3339 date-time with an explicit UTC offset"
        ))
    };

    if bytes.len() < 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return Err(invalid());
    }

    let year = parse_decimal(&bytes[0..4]).ok_or_else(invalid)?;
    let month = parse_decimal(&bytes[5..7]).ok_or_else(invalid)?;
    let day = parse_decimal(&bytes[8..10]).ok_or_else(invalid)?;
    let hour = parse_decimal(&bytes[11..13]).ok_or_else(invalid)?;
    let minute = parse_decimal(&bytes[14..16]).ok_or_else(invalid)?;
    let second = parse_decimal(&bytes[17..19]).ok_or_else(invalid)?;

    if year == 0
        || month == 0
        || month > 12
        || day == 0
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return Err(invalid());
    }

    let mut index = 19;
    let mut fractional_units = 0_i128;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        let precision = index - start;
        if precision == 0 || precision > 18 {
            return Err(invalid());
        }
        let mut fraction = 0_i128;
        for byte in &bytes[start..index] {
            fraction = fraction * 10 + i128::from(*byte - b'0');
        }
        fractional_units = fraction * 10_i128.pow((18 - precision) as u32);
    }

    let offset_seconds = match bytes.get(index) {
        Some(&b'Z') | Some(&b'z') => {
            index += 1;
            0_i128
        }
        Some(&b'+') | Some(&b'-') => {
            let sign = if bytes[index] == b'+' {
                1_i128
            } else {
                -1_i128
            };
            if index + 6 != bytes.len() || bytes[index + 3] != b':' {
                return Err(invalid());
            }
            let offset_hours = parse_decimal(&bytes[index + 1..index + 3]).ok_or_else(invalid)?;
            let offset_minutes = parse_decimal(&bytes[index + 4..index + 6]).ok_or_else(invalid)?;
            if offset_hours > 23 || offset_minutes > 59 {
                return Err(invalid());
            }
            index += 6;
            sign * i128::from(offset_hours * 3_600 + offset_minutes * 60)
        }
        _ => return Err(invalid()),
    };
    if index != bytes.len() {
        return Err(invalid());
    }

    let days = days_from_civil(i64::from(year), month, day);
    let local_seconds = i128::from(days) * 86_400
        + i128::from(hour) * 3_600
        + i128::from(minute) * 60
        + i128::from(second);
    Ok((local_seconds - offset_seconds) * FRACTION_SCALE + fractional_units)
}

impl OperationReceipt {
    pub fn validate(&self) -> Result<(), ReceiptError> {
        if self.schema_version != 1 {
            return Err(ReceiptError::Invalid(
                "unsupported schema_version".to_owned(),
            ));
        }
        if self.revision == 0 || self.revision > MAX_SAFE_INTEGER {
            return Err(ReceiptError::Invalid(
                "revision must be a positive safe integer".to_owned(),
            ));
        }
        if !valid_identifier(&self.operation_id)
            || !valid_tenant_id(&self.tenant_id)
            || !valid_identifier(&self.producer_id)
            || !valid_identifier(&self.consumer_id)
            || !valid_identifier(&self.destination_ref)
        {
            return Err(ReceiptError::Invalid(
                "one or more identifiers are invalid".to_owned(),
            ));
        }

        let created_at = parse_timestamp(&self.created_at, "created_at")?;
        let updated_at = parse_timestamp(&self.updated_at, "updated_at")?;
        let expires_at = parse_timestamp(&self.expires_at, "expires_at")?;
        if expires_at <= created_at {
            return Err(ReceiptError::Invalid(
                "expires_at must follow created_at".to_owned(),
            ));
        }
        if updated_at < created_at {
            return Err(ReceiptError::Invalid(
                "updated_at precedes created_at".to_owned(),
            ));
        }

        if self.attempt_count > MAX_SAFE_INTEGER
            || self.retry_count > MAX_SAFE_INTEGER
            || self.retry_count > self.attempt_count
        {
            return Err(ReceiptError::Invalid(
                "attempt/retry counters are outside the safe integer range".to_owned(),
            ));
        }
        match self.status {
            ReceiptStatus::Queued if self.attempt_count != 0 || self.retry_count != 0 => {
                return Err(ReceiptError::Invalid(
                    "queued receipt cannot have attempts or retries".to_owned(),
                ));
            }
            ReceiptStatus::Attempted
            | ReceiptStatus::Accepted
            | ReceiptStatus::Delivered
            | ReceiptStatus::Failed
                if self.attempt_count == 0 =>
            {
                return Err(ReceiptError::Invalid(
                    "this status requires at least one attempt".to_owned(),
                ));
            }
            _ => {}
        }

        match (&self.status, &self.failure) {
            (ReceiptStatus::Failed, Some(failure)) => {
                if !valid_failure_code(&failure.code) {
                    return Err(ReceiptError::Invalid("failure code is invalid".to_owned()));
                }
            }
            (ReceiptStatus::Failed, None) => {
                return Err(ReceiptError::Invalid(
                    "failed receipt requires normalized failure details".to_owned(),
                ));
            }
            (_, Some(_)) => {
                return Err(ReceiptError::Invalid(
                    "failure is allowed only for failed receipts".to_owned(),
                ));
            }
            (_, None) => {}
        }

        if self
            .correlation_id
            .as_deref()
            .is_some_and(|value| !valid_identifier(value))
        {
            return Err(ReceiptError::Invalid(
                "correlation_id is invalid".to_owned(),
            ));
        }
        parse_trace_context(self.traceparent.as_deref(), self.tracestate.as_deref())?;
        Ok(())
    }

    pub fn validate_for_tenant(&self, authenticated_tenant_id: &str) -> Result<(), ReceiptError> {
        self.validate()?;
        if self.tenant_id != authenticated_tenant_id {
            return Err(ReceiptError::TenantMismatch);
        }
        Ok(())
    }

    pub fn validate_initial(&self) -> Result<(), ReceiptError> {
        self.validate()?;
        if self.revision != 1
            || self.status != ReceiptStatus::Queued
            || self.attempt_count != 0
            || self.retry_count != 0
            || self.updated_at != self.created_at
        {
            return Err(ReceiptError::Invalid(
                "the first receipt revision must be queued with zero attempts and updated_at equal to created_at".to_owned(),
            ));
        }
        Ok(())
    }

    pub fn apply_update(&self, incoming: &Self) -> Result<ReceiptUpdateOutcome, ReceiptError> {
        self.validate()?;
        incoming.validate()?;

        let immutable_fields_match = self.schema_version == incoming.schema_version
            && self.operation_id == incoming.operation_id
            && self.tenant_id == incoming.tenant_id
            && self.producer_id == incoming.producer_id
            && self.consumer_id == incoming.consumer_id
            && self.destination_ref == incoming.destination_ref
            && self.created_at == incoming.created_at
            && self.expires_at == incoming.expires_at
            && self.correlation_id == incoming.correlation_id
            && self.traceparent == incoming.traceparent
            && self.tracestate == incoming.tracestate;
        if !immutable_fields_match {
            return Err(ReceiptError::Conflict);
        }

        if incoming.revision < self.revision {
            return Ok(ReceiptUpdateOutcome::Stale);
        }
        if incoming.revision == self.revision {
            return if self == incoming {
                Ok(ReceiptUpdateOutcome::Duplicate)
            } else {
                Err(ReceiptError::Conflict)
            };
        }
        if incoming.revision != self.revision + 1 {
            return Err(ReceiptError::OutOfOrder);
        }
        if self.status.is_terminal() {
            return Err(ReceiptError::Conflict);
        }

        let transition_allowed = match self.status {
            ReceiptStatus::Queued => matches!(
                incoming.status,
                ReceiptStatus::Attempted | ReceiptStatus::Failed | ReceiptStatus::Expired
            ),
            ReceiptStatus::Attempted => matches!(
                incoming.status,
                ReceiptStatus::Attempted
                    | ReceiptStatus::Accepted
                    | ReceiptStatus::Delivered
                    | ReceiptStatus::Failed
                    | ReceiptStatus::Expired
            ),
            ReceiptStatus::Accepted => matches!(
                incoming.status,
                ReceiptStatus::Delivered | ReceiptStatus::Failed | ReceiptStatus::Expired
            ),
            ReceiptStatus::Delivered | ReceiptStatus::Failed | ReceiptStatus::Expired => false,
        };
        if !transition_allowed
            || incoming.attempt_count < self.attempt_count
            || incoming.retry_count < self.retry_count
        {
            return Err(ReceiptError::Conflict);
        }

        let current_updated_at = parse_timestamp(&self.updated_at, "updated_at")?;
        let incoming_updated_at = parse_timestamp(&incoming.updated_at, "updated_at")?;
        if incoming_updated_at <= current_updated_at {
            return Err(ReceiptError::Conflict);
        }

        if self.status == ReceiptStatus::Queued
            && incoming.status == ReceiptStatus::Attempted
            && (incoming.attempt_count != 1 || incoming.retry_count != 0)
        {
            return Err(ReceiptError::Conflict);
        }
        if self.status == ReceiptStatus::Attempted
            && incoming.status == ReceiptStatus::Attempted
            && (incoming.attempt_count != self.attempt_count + 1
                || incoming.retry_count != self.retry_count + 1)
        {
            return Err(ReceiptError::Conflict);
        }
        Ok(ReceiptUpdateOutcome::Updated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queued() -> OperationReceipt {
        OperationReceipt {
            schema_version: 1,
            revision: 1,
            operation_id: "operation-01".to_owned(),
            tenant_id: "tenant-a".to_owned(),
            producer_id: "checkout".to_owned(),
            consumer_id: "orders".to_owned(),
            destination_ref: "orders-primary".to_owned(),
            status: ReceiptStatus::Queued,
            created_at: "2026-12-17T00:00:00Z".to_owned(),
            updated_at: "2026-12-17T00:00:00Z".to_owned(),
            expires_at: "2026-12-18T00:00:00Z".to_owned(),
            attempt_count: 0,
            retry_count: 0,
            correlation_id: Some("checkout-request-01".to_owned()),
            traceparent: Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01".to_owned()),
            tracestate: Some("congo=t61rcWkgMzE,2vendor=level-two-key".to_owned()),
            failure: None,
        }
    }

    fn next(
        current: &OperationReceipt,
        revision: u64,
        status: ReceiptStatus,
        attempt_count: u64,
        retry_count: u64,
        updated_at: &str,
    ) -> OperationReceipt {
        let mut receipt = current.clone();
        receipt.revision = revision;
        receipt.status = status;
        receipt.attempt_count = attempt_count;
        receipt.retry_count = retry_count;
        receipt.updated_at = updated_at.to_owned();
        receipt
    }

    #[test]
    fn validates_v1_receipt_and_enforces_attempt_retry_transitions() {
        let queued = queued();
        queued.validate_initial().unwrap();
        let attempted = next(
            &queued,
            2,
            ReceiptStatus::Attempted,
            1,
            0,
            "2026-12-17T00:00:01Z",
        );
        assert_eq!(
            queued.apply_update(&attempted).unwrap(),
            ReceiptUpdateOutcome::Updated
        );
        let retried = next(
            &attempted,
            3,
            ReceiptStatus::Attempted,
            2,
            1,
            "2026-12-17T00:00:02Z",
        );
        assert_eq!(
            attempted.apply_update(&retried).unwrap(),
            ReceiptUpdateOutcome::Updated
        );
        let accepted = next(
            &retried,
            4,
            ReceiptStatus::Accepted,
            2,
            1,
            "2026-12-17T00:00:03Z",
        );
        assert_eq!(
            retried.apply_update(&accepted).unwrap(),
            ReceiptUpdateOutcome::Updated
        );
        let delivered = next(
            &accepted,
            5,
            ReceiptStatus::Delivered,
            2,
            1,
            "2026-12-17T00:00:04Z",
        );
        assert_eq!(
            accepted.apply_update(&delivered).unwrap(),
            ReceiptUpdateOutcome::Updated
        );
    }

    #[test]
    fn duplicate_stale_conflicting_and_out_of_order_revisions_are_deterministic() {
        let queued = queued();
        let attempted = next(
            &queued,
            2,
            ReceiptStatus::Attempted,
            1,
            0,
            "2026-12-17T00:00:01Z",
        );
        assert_eq!(
            attempted.apply_update(&attempted).unwrap(),
            ReceiptUpdateOutcome::Duplicate
        );
        assert_eq!(
            attempted.apply_update(&queued).unwrap(),
            ReceiptUpdateOutcome::Stale
        );
        let mut conflicting = attempted.clone();
        conflicting.destination_ref = "orders-secondary".to_owned();
        assert_eq!(
            attempted.apply_update(&conflicting),
            Err(ReceiptError::Conflict)
        );
        let skipped = next(
            &attempted,
            4,
            ReceiptStatus::Accepted,
            1,
            0,
            "2026-12-17T00:00:02Z",
        );
        assert_eq!(
            attempted.apply_update(&skipped),
            Err(ReceiptError::OutOfOrder)
        );
    }

    #[test]
    fn terminal_receipts_cannot_transition() {
        let queued = queued();
        let attempted = next(
            &queued,
            2,
            ReceiptStatus::Attempted,
            1,
            0,
            "2026-12-17T00:00:01Z",
        );
        let delivered = next(
            &attempted,
            3,
            ReceiptStatus::Delivered,
            1,
            0,
            "2026-12-17T00:00:02Z",
        );
        assert_eq!(
            attempted.apply_update(&delivered).unwrap(),
            ReceiptUpdateOutcome::Updated
        );
        let later = next(
            &delivered,
            4,
            ReceiptStatus::Attempted,
            2,
            1,
            "2026-12-17T00:00:03Z",
        );
        assert_eq!(delivered.apply_update(&later), Err(ReceiptError::Conflict));
    }

    #[test]
    fn expiry_must_follow_operation_creation() {
        let mut receipt = queued();
        receipt.expires_at = "2026-12-16T23:59:59Z".to_owned();
        assert!(matches!(
            receipt.validate(),
            Err(ReceiptError::Invalid(message)) if message == "expires_at must follow created_at"
        ));
    }

    #[test]
    fn collector_matches_shared_v12_receipt_validation_and_compatibility_vectors() {
        let suite: serde_json::Value =
            serde_json::from_str(include_str!("../../spec/conformance/v1.2/receipt.json"))
                .unwrap();
        for group in ["validationCases", "compatibilityCases"] {
            for vector in suite[group].as_array().unwrap() {
                let id = vector["id"].as_str().unwrap();
                let expected_valid = vector["expected"].as_str() == Some("valid");
                let parsed = serde_json::from_value::<OperationReceipt>(vector["receipt"].clone());
                let actual_valid = parsed
                    .map(|receipt| receipt.validate().is_ok())
                    .unwrap_or(false);
                assert_eq!(actual_valid, expected_valid, "{group}: {id}");
            }
        }
    }

    #[test]
    fn rejects_unknown_fields_null_optionals_and_invalid_trace_context() {
        let unknown = r#"{"schema_version":1,"revision":1,"operation_id":"op","tenant_id":"tenant-a","producer_id":"p","consumer_id":"c","destination_ref":"d","status":"queued","created_at":"2026-12-17T00:00:00Z","updated_at":"2026-12-17T00:00:00Z","expires_at":"2026-12-18T00:00:00Z","attempt_count":0,"retry_count":0,"unexpected":true}"#;
        assert!(serde_json::from_str::<OperationReceipt>(unknown).is_err());
        let null_optional = r#"{"schema_version":1,"revision":1,"operation_id":"op","tenant_id":"tenant-a","producer_id":"p","consumer_id":"c","destination_ref":"d","status":"queued","created_at":"2026-12-17T00:00:00Z","updated_at":"2026-12-17T00:00:00Z","expires_at":"2026-12-18T00:00:00Z","attempt_count":0,"retry_count":0,"correlation_id":null}"#;
        assert!(serde_json::from_str::<OperationReceipt>(null_optional).is_err());
        let mut invalid_trace = queued();
        invalid_trace.traceparent = Some("00-invalid".to_owned());
        assert!(invalid_trace.validate().is_err());
    }

    #[test]
    fn requires_normalized_failure_only_for_failed_receipts() {
        let mut failed = queued();
        failed.status = ReceiptStatus::Failed;
        failed.attempt_count = 1;
        failed.failure = Some(ReceiptFailure {
            category: FailureCategory::Consumer,
            code: "DESTINATION_REJECTED".to_owned(),
        });
        failed.validate().unwrap();
        failed.failure.as_mut().unwrap().code = "free form exception".to_owned();
        assert!(failed.validate().is_err());
        let mut non_failed = queued();
        non_failed.failure = Some(ReceiptFailure {
            category: FailureCategory::Unknown,
            code: "UNKNOWN".to_owned(),
        });
        assert!(non_failed.validate().is_err());
    }

    #[test]
    fn timestamp_parser_normalizes_offsets_and_rejects_invalid_calendar_values() {
        let utc = parse_timestamp("2026-12-17T00:00:00Z", "created_at").unwrap();
        let offset = parse_timestamp("2026-12-17T02:00:00+02:00", "created_at").unwrap();
        assert_eq!(utc, offset);

        let fraction_a =
            parse_timestamp("2026-12-17T00:00:00.000000000000000001Z", "updated_at").unwrap();
        let fraction_b =
            parse_timestamp("2026-12-17T00:00:00.000000000000000000Z", "updated_at").unwrap();
        assert!(fraction_a > fraction_b);

        assert!(parse_timestamp("2026-02-30T00:00:00Z", "created_at").is_err());
        assert!(parse_timestamp("2025-02-29T00:00:00Z", "created_at").is_err());
        assert!(parse_timestamp("2024-02-29T00:00:00Z", "created_at").is_ok());
        assert!(parse_timestamp("2026-12-17T00:00:00", "created_at").is_err());
    }

    #[test]
    fn validates_w3c_tracestate_level_two_bounds_and_optional_whitespace() {
        let mut receipt = queued();
        receipt.tracestate = Some("".to_owned());
        assert!(receipt.validate().is_ok());
        receipt.tracestate = Some(", vendor=value , ,2vendor=next".to_owned());
        assert!(receipt.validate().is_ok());
        let exactly_32 = (0..32)
            .map(|index| format!("v{index}=x"))
            .collect::<Vec<_>>()
            .join(",");
        receipt.tracestate = Some(exactly_32);
        assert!(receipt.validate().is_ok());
        receipt.tracestate = Some(format!("v={}", "x".repeat(256)));
        assert!(receipt.validate().is_ok());
        for invalid in [
            "vendor=one,vendor=two",
            "Vendor=value",
            "vendor=bad,value",
            "vendor=bad\tvalue",
            "vendor=é",
            "vendor=",
            "v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x,v=x",
        ] {
            receipt.tracestate = Some(invalid.to_owned());
            assert!(receipt.validate().is_err(), "accepted invalid tracestate: {invalid}");
        }
        receipt.tracestate = Some(format!("vendor={}", "x".repeat(257)));
        assert!(receipt.validate().is_err());
        receipt.tracestate = Some("v=x".repeat(171));
        assert!(receipt.validate().is_err());
    }

    #[test]
    fn tracestate_requires_traceparent_and_is_immutable() {
        let mut without_parent = queued();
        without_parent.traceparent = None;
        assert!(without_parent.validate().is_err());

        let current = queued();
        let mut changed = next(
            &current,
            2,
            ReceiptStatus::Attempted,
            1,
            0,
            "2026-12-17T00:00:01Z",
        );
        changed.tracestate = Some("congo=changed".to_owned());
        assert_eq!(current.apply_update(&changed), Err(ReceiptError::Conflict));
    }

    #[test]
    fn old_receipt_json_without_tracestate_remains_readable() {
        let mut value = serde_json::to_value(queued()).unwrap();
        value.as_object_mut().unwrap().remove("tracestate");
        let decoded: OperationReceipt = serde_json::from_value(value).unwrap();
        assert_eq!(decoded.tracestate, None);
    }

    #[test]
    fn rejects_all_zero_traceparent_identifiers() {
        let mut receipt = queued();
        receipt.traceparent =
            Some("00-00000000000000000000000000000000-00f067aa0ba902b7-01".to_owned());
        assert!(receipt.validate().is_err());
        receipt.traceparent =
            Some("00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01".to_owned());
        assert!(receipt.validate().is_err());
    }
    #[test]
    fn accepts_w3c_trace_flags_as_two_lowercase_hex_digits() {
        let mut receipt = queued();
        for flags in ["00", "01", "02", "03", "ff"] {
            receipt.traceparent = Some(format!(
                "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-{flags}"
            ));
            receipt.validate().unwrap();
        }
        receipt.traceparent =
            Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-0G".to_owned());
        assert!(receipt.validate().is_err());
    }
}
