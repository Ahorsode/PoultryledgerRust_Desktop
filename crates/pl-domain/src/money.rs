//! Money. The web stores money as Postgres `Decimal`; the desktop uses
//! `rust_decimal::Decimal` and stores it in SQLite as TEXT. Never f32/f64.

use std::fmt;
use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// An exact money amount. Serialised as a JSON string, like Prisma's Decimal.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Money(#[serde(with = "rust_decimal::serde::str")] pub Decimal);

/// Exact quantities (bags of feed, stock levels) are decimals too, stored the same way.
pub type Quantity = Money;

impl Money {
    pub const ZERO: Money = Money(Decimal::ZERO);

    /// The TEXT form stored in SQLite.
    pub fn to_db_text(self) -> String {
        self.0.normalize().to_string()
    }

    /// Parses the TEXT form stored in SQLite.
    pub fn from_db_text(text: &str) -> Result<Self, rust_decimal::Error> {
        Decimal::from_str(text).map(Money)
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::ops::Add for Money {
    type Output = Money;
    fn add(self, rhs: Money) -> Money {
        Money(self.0 + rhs.0)
    }
}

impl Money {
    pub fn max(self, other: Money) -> Money {
        if self >= other {
            self
        } else {
            other
        }
    }
}

impl Money {
    /// What a Postgres `Decimal(15, 2)` column keeps: two decimals, halves away
    /// from zero. `None` when the value has more than 13 digits before the point.
    pub fn to_cents_column(self) -> Option<Money> {
        let v = self
            .0
            .round_dp_with_strategy(2, rust_decimal::RoundingStrategy::MidpointAwayFromZero);
        (v.abs() < Decimal::from(10_000_000_000_000_i64)).then_some(Money(v))
    }
}

impl std::ops::Mul for Money {
    type Output = Money;
    fn mul(self, rhs: Money) -> Money {
        Money(self.0 * rhs.0)
    }
}

impl std::iter::Sum for Money {
    fn sum<I: Iterator<Item = Money>>(iter: I) -> Money {
        iter.fold(Money::ZERO, |a, b| a + b)
    }
}

impl std::ops::Sub for Money {
    type Output = Money;
    fn sub(self, rhs: Money) -> Money {
        Money(self.0 - rhs.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_exactly() {
        let a = Money::from_db_text("0.1").unwrap();
        let b = Money::from_db_text("0.2").unwrap();
        assert_eq!((a + b).to_db_text(), "0.3");
    }

    #[test]
    fn round_trips_db_text() {
        for s in ["0", "12.5", "-3.75", "1234567890123.45"] {
            assert_eq!(Money::from_db_text(s).unwrap().to_db_text(), s);
        }
    }

    #[test]
    fn cents_columns_round_like_postgres() {
        let m = |s: &str| Money::from_db_text(s).unwrap();
        assert_eq!(m("2.345").to_cents_column(), Some(m("2.35")));
        assert_eq!(m("-2.345").to_cents_column(), Some(m("-2.35")));
        assert_eq!(
            m("9999999999999.99").to_cents_column(),
            Some(m("9999999999999.99"))
        );
        assert_eq!(m("10000000000000").to_cents_column(), None);
    }

    #[test]
    fn json_is_a_string() {
        let m = Money::from_db_text("19.99").unwrap();
        assert_eq!(serde_json::to_string(&m).unwrap(), "\"19.99\"");
        let back: Money = serde_json::from_str("\"19.99\"").unwrap();
        assert_eq!(back, m);
    }
}
