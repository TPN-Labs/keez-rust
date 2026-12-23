use rust_decimal::Decimal;
use serde::Serialize;

use crate::{ItemCategory, MeasureUnit, number};

/// An item to create.
///
/// The default has an empty name, category and currency, which have to be set.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateItemRequest {
    /// Name, unique among the client's items. At most 500 characters. Keez removes Romanian
    /// accents when it saves the name.
    pub name: String,
    /// Code. At most 50 characters. Keez generates one if it is `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Keez category. It determines the VAT rate.
    pub category_external_id: ItemCategory,
    /// ISO 4217 currency code, e.g. `RON`.
    pub currency_code: String,
    /// Unit of measure.
    pub measure_unit_id: MeasureUnit,
    /// Whether the item is shown in the Keez UI. Defaults to `true`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
    /// Whether the item is subject to excise duty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_excise: Option<bool>,
    /// Excise value. Required if `has_excise` is `true`.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub excise_value: Option<Decimal>,
    /// Whether the item can be used in the stock module.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_stockable: Option<bool>,
}

impl Default for CreateItemRequest {
    fn default() -> Self {
        Self {
            name: String::new(),
            code: None,
            // Not a real category: a forgotten one must fail, not set a wrong VAT rate.
            category_external_id: ItemCategory::Other(String::new()),
            currency_code: String::new(),
            measure_unit_id: MeasureUnit::default(),
            is_active: None,
            has_excise: None,
            excise_value: None,
            is_stockable: None,
        }
    }
}

/// Replacement for a whole item: fields left as `None` are not preserved.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateItemRequest {
    /// Name, unique among the client's items. At most 500 characters. Keez removes Romanian
    /// accents when it saves the name.
    pub name: String,
    /// Code. At most 50 characters. Pass the current code to keep it: `None` makes Keez generate
    /// a new one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Keez category. It determines the VAT rate.
    pub category_external_id: ItemCategory,
    /// ISO 4217 currency code, e.g. `RON`.
    pub currency_code: String,
    /// Unit of measure.
    pub measure_unit_id: MeasureUnit,
    /// Whether the item is shown in the Keez UI.
    pub is_active: bool,
    /// Whether the item is subject to excise duty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_excise: Option<bool>,
    /// Excise value. Required if `has_excise` is `true`.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub excise_value: Option<Decimal>,
    /// Whether the item can be used in the stock module.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_stockable: Option<bool>,
}

/// Changes to an item. Fields left as `None` are not modified.
///
/// The unit of measure is missing because Keez only changes it on a full
/// [`update`](crate::ItemClient::update).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchItemRequest {
    /// New name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// New category.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_external_id: Option<ItemCategory>,
    /// New currency.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency_code: Option<String>,
    /// Shows or hides the item in the Keez UI.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
    /// Whether the item is subject to excise duty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_excise: Option<bool>,
    /// New excise value.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub excise_value: Option<Decimal>,
    /// Whether the item can be used in the stock module.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_stockable: Option<bool>,
}
