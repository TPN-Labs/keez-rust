use futures_core::Stream;
use futures_util::{TryStreamExt, stream};
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};

use crate::Error;

const DEFAULT_PAGE_SIZE: u32 = 100;

/// One page of results.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Page<T> {
    /// Index of the first record in the page.
    pub first: Option<u64>,
    /// Index of the last record in the page. `None` for an empty page.
    ///
    /// The exception is an `offset` beyond the last invoice, where Keez gives the index of that
    /// invoice.
    pub last: Option<u64>,
    /// Total number of matching records.
    ///
    /// Keez reports no total for items, so there it is set only when neither
    /// `offset` nor `count` was given.
    pub records_count: Option<u64>,
    /// Records in the page.
    pub data: Vec<T>,
}

/// Direction of an [`OrderBy`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Lowest value first.
    #[default]
    Asc,
    /// Highest value first.
    Desc,
}

/// Sorts a list by one property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OrderBy<P> {
    /// Property to sort by.
    pub property: P,
    /// Direction to sort in.
    pub direction: Direction,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope<T> {
    first: Option<u64>,
    /// -1 if no record matches.
    last: Option<i64>,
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
            last: page.last.and_then(|last| last.try_into().ok()),
            records_count: page.records_count,
            data: page.data,
        })
    }
}

/// A condition of the `filter` parameter.
pub(crate) struct Condition {
    /// Field the caller set, as shown in errors.
    pub field: &'static str,
    /// Keez property, with its operator if it is not the default `eq`, e.g. `documentDate[gte]`.
    pub target: &'static str,
    pub value: Option<String>,
}

/// Builds the query parameters of a list. Keez ignores any other parameter.
pub(crate) fn query(
    offset: Option<u32>,
    count: Option<u32>,
    conditions: impl IntoIterator<Item = Condition>,
    order: impl IntoIterator<Item = (&'static str, Direction)>,
) -> Result<Vec<(&'static str, String)>, Error> {
    let mut query = Vec::new();
    if let Some(offset) = offset {
        query.push(("offset", offset.to_string()));
    }
    if let Some(count) = count {
        // Keez ignores a 0 and returns every record.
        if count == 0 {
            return Err(Error::validation(
                "Invalid \"count\": expected a positive integer, got 0".to_owned(),
            ));
        }
        query.push(("count", count.to_string()));
    }

    let mut filter = Vec::new();
    for condition in conditions {
        let Some(value) = condition.value.filter(|value| !value.is_empty()) else {
            continue;
        };
        // Keez splits the filter on this word, documents no way to escape it, and
        // silently drops the rest, so the call would return the wrong records.
        if contains_and(&value) {
            return Err(Error::validation(format!(
                "Invalid \"{}\" filter: Keez filter values cannot contain the word \"and\"",
                condition.field
            )));
        }
        filter.push(format!("{}:{value}", condition.target));
    }
    if !filter.is_empty() {
        query.push(("filter", filter.join(" AND ")));
    }

    let order: Vec<_> = order
        .into_iter()
        .map(|(property, direction)| match direction {
            Direction::Asc => format!("{property} ASC"),
            Direction::Desc => format!("{property} DESC"),
        })
        .collect();
    if !order.is_empty() {
        // Keez documents " AND " here too, but then sorts by the first property
        // only, always ascending. The comma sorts correctly on staging.
        query.push(("order", order.join(",")));
    }
    Ok(query)
}

/// Whether `value` contains "and" as a separate word, in any letter case.
fn contains_and(value: &str) -> bool {
    value
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|word| word.eq_ignore_ascii_case("and"))
}

/// Yields the rows of a list one by one, starting at `offset`.
///
/// `fetch` gets the offset and the size of a page, and is called only once its
/// rows are needed. The end is a page with fewer rows than asked for, because
/// Keez reports no total for items.
pub(crate) fn iterate<T, F, Fut>(
    offset: Option<u32>,
    count: Option<u32>,
    page_size: Option<u32>,
    fetch: F,
) -> impl Stream<Item = Result<T, Error>> + Send
where
    T: Send,
    F: Fn(u32, u32) -> Fut + Send,
    Fut: Future<Output = Result<Page<T>, Error>> + Send,
{
    let page_size = page_size.unwrap_or(DEFAULT_PAGE_SIZE);
    let start = if count.is_some() {
        Err(Error::validation(
            "Invalid \"count\": use \"page_size\" to set how many records each request reads"
                .to_owned(),
        ))
    } else if page_size == 0 {
        Err(Error::validation(
            "Invalid \"page_size\": expected a positive integer, got 0".to_owned(),
        ))
    } else {
        Ok(Some(offset.unwrap_or(0)))
    };
    // The state is the offset of the next page, or `None` after the last one.
    stream::try_unfold(start, move |next| {
        let page = next.map(|next| next.map(|offset| (offset, fetch(offset, page_size))));
        async move {
            let Some((offset, page)) = page? else {
                return Ok(None);
            };
            let rows = page.await?.data;
            let next = match u32::try_from(rows.len()) {
                Ok(len) if len >= page_size => offset.checked_add(len),
                _ => None,
            };
            Ok(Some((stream::iter(rows.into_iter().map(Ok)), Ok(next))))
        }
    })
    .try_flatten()
}
