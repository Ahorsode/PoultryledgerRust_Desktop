//! Weighings (`logWeight` in `dashboard-actions.ts`), recorded from a flock's
//! quick log. The web has no permission check and no range check; the column
//! is `Decimal(10, 3)`, so the weight is kept to three decimals and anything
//! the column cannot hold fails with the action's message.

use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::money::Quantity;
use crate::{time, DomainError};

pub const LOG_FAILED: &str = "Failed to log weight";

/// `Decimal(10, 3)`: up to 7 digits before the point.
const LIMIT: Decimal = Decimal::from_parts(10_000_000, 0, 0, false, 0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeightLogArgs {
    pub id: String,
    pub batch_id: String,
    /// Average weight of one bird, in kg.
    pub average_weight: Quantity,
    /// `YYYY-MM-DD` as typed, or a stored timestamp once normalized.
    pub log_date: String,
    pub at: String,
}

impl WeightLogArgs {
    /// Rounds to the column's three decimals and turns the date into a timestamp.
    pub fn validate(self) -> Result<Self, DomainError> {
        let date = self.log_date.trim();
        let log_date = time::normalize(date)
            .or_else(|| time::date_input_to_timestamp(date))
            .ok_or_else(|| DomainError::failed(LOG_FAILED))?;
        let w = self
            .average_weight
            .0
            .round_dp_with_strategy(3, RoundingStrategy::MidpointAwayFromZero);
        if self.batch_id.is_empty() || w.abs() >= LIMIT {
            return Err(DomainError::failed(LOG_FAILED));
        }
        Ok(Self {
            average_weight: Quantity::from_db_text(&w.normalize().to_string()).expect("decimal"),
            log_date,
            ..self
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(w: &str, date: &str) -> WeightLogArgs {
        WeightLogArgs {
            id: "w".into(),
            batch_id: "b".into(),
            average_weight: Quantity::from_db_text(w).unwrap(),
            log_date: date.into(),
            at: String::new(),
        }
    }

    #[test]
    fn keeps_three_decimals_and_a_utc_day() {
        let a = args("1.23456", "2026-12-21").validate().unwrap();
        assert_eq!(a.average_weight.to_db_text(), "1.235");
        assert_eq!(a.log_date, "2026-12-21T00:00:00.000Z");
        assert_eq!(a.clone().validate().unwrap(), a);
    }

    #[test]
    fn refuses_what_the_column_cannot_hold() {
        assert_eq!(
            args("10000000", "2026-12-21")
                .validate()
                .unwrap_err()
                .to_string(),
            LOG_FAILED
        );
        assert_eq!(
            args("1", "someday").validate().unwrap_err().to_string(),
            LOG_FAILED
        );
        assert!(args("9999999.999", "2026-12-21").validate().is_ok());
    }
}
