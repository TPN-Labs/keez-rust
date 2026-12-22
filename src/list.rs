use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};

/// One page of results.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Page<T> {
    /// Index of the first record in the page.
    pub first: Option<u64>,
    /// Index of the last record in the page.
    pub last: Option<u64>,
    /// Total number of matching records.
    pub records_count: Option<u64>,
    /// Records in the page.
    pub data: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope<T> {
    first: Option<u64>,
    last: Option<u64>,
    records_count: Option<u64>,
    data: Vec<T>,
}

/// Keez's documentation shows lists as bare arrays, while `keez-node` expects
/// them wrapped in an envelope. Both are accepted.
impl<'de, T: DeserializeOwned> Deserialize<'de> for Page<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Not an untagged enum, because those hide which field was wrong.
        let value = serde_json::Value::deserialize(deserializer)?;
        let page = if value.is_array() {
            Envelope {
                first: None,
                last: None,
                records_count: None,
                data: serde_json::from_value(value).map_err(D::Error::custom)?,
            }
        } else {
            serde_json::from_value(value).map_err(D::Error::custom)?
        };
        Ok(Self {
            first: page.first,
            last: page.last,
            records_count: page.records_count,
            data: page.data,
        })
    }
}

/// Builds the `offset`, `count` and `filter` query parameters.
///
/// Conditions are `property:value` or `property[operator]:value` pairs.
pub(crate) fn query(
    offset: Option<u32>,
    count: Option<u32>,
    conditions: &[(&str, Option<String>)],
) -> Vec<(&'static str, String)> {
    let mut query = Vec::new();
    if let Some(offset) = offset {
        query.push(("offset", offset.to_string()));
    }
    if let Some(count) = count {
        query.push(("count", count.to_string()));
    }
    let filter: Vec<String> = conditions
        .iter()
        .filter_map(|(property, value)| Some(format!("{property}:{}", value.as_ref()?)))
        .collect();
    if !filter.is_empty() {
        query.push(("filter", filter.join(" AND ")));
    }
    query
}
