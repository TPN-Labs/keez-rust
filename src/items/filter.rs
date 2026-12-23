use crate::list::{Condition, OrderBy, query};
use crate::{Error, ItemCategory};

/// Property items can be sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemOrderProperty {
    /// Name.
    Name,
    /// Code.
    Code,
    /// Currency code.
    CurrencyCode,
    /// Whether the item is active.
    IsActive,
    /// Price on the most recent invoice that used the item.
    LastPrice,
    /// Code of the category.
    CategoryExternalId,
    /// Category name.
    CategoryName,
}

impl ItemOrderProperty {
    /// The property as Keez spells it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Code => "code",
            Self::CurrencyCode => "currencyCode",
            Self::IsActive => "isActive",
            Self::LastPrice => "lastPrice",
            Self::CategoryExternalId => "categoryExternalId",
            Self::CategoryName => "categoryName",
        }
    }
}

/// Filters for [`ItemClient::get_all`](crate::ItemClient::get_all).
///
/// Conditions are combined with AND, and empty texts are left out. A text cannot
/// contain the separate word "and" in any letter case: Keez splits the filter on
/// it, so such a call fails with [`Error::Validation`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemFilterParams {
    /// Position of the first record to return, starting at 0.
    pub offset: Option<u32>,
    /// Number of records to return, at least 1. Keez returns all of them by default.
    pub count: Option<u32>,
    /// Exact name, as Keez stores it: without Romanian accents, e.g. `curatenie`.
    pub name: Option<String>,
    /// Exact code.
    pub code: Option<String>,
    /// Exact category.
    pub category_external_id: Option<ItemCategory>,
    /// Exact ISO 4217 currency code.
    pub currency_code: Option<String>,
    /// Active status.
    pub is_active: Option<bool>,
    /// Properties to sort by, the most significant one first.
    pub order: Vec<OrderBy<ItemOrderProperty>>,
}

impl ItemFilterParams {
    pub(super) fn query(&self) -> Result<Vec<(&'static str, String)>, Error> {
        query(
            self.offset,
            self.count,
            [
                Condition {
                    field: "name",
                    target: "name[eq]",
                    value: self.name.clone(),
                },
                Condition {
                    field: "code",
                    target: "code[eq]",
                    value: self.code.clone(),
                },
                Condition {
                    field: "category_external_id",
                    target: "categoryExternalId[eq]",
                    value: self.category_external_id.as_ref().map(|c| c.to_string()),
                },
                Condition {
                    field: "currency_code",
                    target: "currencyCode[eq]",
                    value: self.currency_code.clone(),
                },
                Condition {
                    field: "is_active",
                    target: "isActive[eq]",
                    value: self.is_active.map(|v| v.to_string()),
                },
            ],
            self.order
                .iter()
                .map(|o| (o.property.as_str(), o.direction)),
        )
    }
}
