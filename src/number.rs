//! Writes [`Decimal`]s as JSON numbers, which is what Keez expects.
//!
//! `rust_decimal`'s own feature flags for this would change how every `Decimal`
//! in the dependent application is serialized, so it is done per field instead.

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::{Serialize, Serializer};

pub(crate) fn serialize<S: Serializer>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
    let value = value.normalize();
    if value.is_integer() {
        if let Some(integer) = value.to_i64() {
            return integer.serialize(serializer);
        }
    }
    // Going through the decimal text yields the closest double, which is then
    // written with the shortest digits that identify it: 0.1 stays 0.1.
    value
        .to_string()
        .parse::<f64>()
        .map_err(serde::ser::Error::custom)?
        .serialize(serializer)
}

pub(crate) mod option {
    use super::*;

    pub(crate) fn serialize<S: Serializer>(
        value: &Option<Decimal>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(value) => super::serialize(value, serializer),
            None => serializer.serialize_none(),
        }
    }
}
