use rust_decimal::Decimal;
use serde::Serialize;

use crate::{MeasureUnit, number};

/// An item to create, or the full replacement for an existing one.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateItemRequest {
    /// Name, unique among the client's items. At most 500 characters.
    pub name: String,
    /// Code. At most 50 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Keez category, e.g. `MISCSRV`. It determines the VAT treatment.
    pub category_external_id: String,
    /// ISO 4217 currency code, e.g. `RON`.
    pub currency_code: String,
    /// Unit of measure.
    pub measure_unit_id: MeasureUnit,
    /// Whether the item is shown in the Keez UI. On creation, defaults to `true`.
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

/// Full replacement for an item; same shape as [`CreateItemRequest`].
pub type UpdateItemRequest = CreateItemRequest;

/// Changes to an item. Fields left as `None` are not modified.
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
    pub category_external_id: Option<String>,
    /// New currency.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency_code: Option<String>,
    /// New unit of measure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measure_unit_id: Option<MeasureUnit>,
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
