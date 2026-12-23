use rust_decimal::Decimal;
use serde::Deserialize;

use crate::list::Page;
use crate::{ItemCategory, MeasureUnit};

/// An item stored in Keez.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ItemResponse {
    /// Keez identifier.
    pub external_id: String,
    /// Name.
    pub name: String,
    /// Code.
    pub code: Option<String>,
    /// Keez category.
    pub category_external_id: Option<ItemCategory>,
    /// Romanian name of the category.
    pub category_name: Option<String>,
    /// ISO 4217 currency code.
    pub currency_code: Option<String>,
    /// Unit of measure.
    pub measure_unit_id: Option<MeasureUnit>,
    /// Whether the item is shown in the Keez UI.
    pub is_active: Option<bool>,
    /// Price on the most recent invoice that used the item.
    pub last_price: Option<Decimal>,
    /// Whether the item is subject to excise duty.
    pub has_excise: Option<bool>,
    /// Excise value.
    pub excise_value: Option<Decimal>,
    /// Whether the item can be used in the stock module.
    pub is_stockable: Option<bool>,
}

/// A page of items.
pub type AllItemsResponse = Page<ItemResponse>;
