use reqwest::Method;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::client::{Created, KeezClient};
use crate::list::{Page, query};
use crate::{Error, MeasureUnit, number};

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
    pub category_external_id: Option<String>,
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

/// Filters for [`ItemClient::get_all`]. Conditions are combined with AND.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemFilterParams {
    /// Position of the first record to return, starting at 0.
    pub offset: Option<u32>,
    /// Number of records to return. Keez returns all of them by default.
    pub count: Option<u32>,
    /// Text the name must contain.
    pub name: Option<String>,
    /// Exact code.
    pub code: Option<String>,
    /// Active status.
    pub is_active: Option<bool>,
}

impl ItemFilterParams {
    fn query(&self) -> Vec<(&'static str, String)> {
        query(
            self.offset,
            self.count,
            &[
                ("name[like]", self.name.clone()),
                ("code", self.code.clone()),
                ("isActive", self.is_active.map(|v| v.to_string())),
            ],
        )
    }
}

/// Item operations. Obtained from [`KeezClient::items`].
#[derive(Debug, Clone, Copy)]
pub struct ItemClient<'a> {
    pub(crate) client: &'a KeezClient,
}

impl ItemClient<'_> {
    /// Lists items, optionally filtered.
    pub async fn get_all(
        &self,
        params: Option<&ItemFilterParams>,
    ) -> Result<AllItemsResponse, Error> {
        let query = params.map(ItemFilterParams::query).unwrap_or_default();
        self.client
            .scoped_request("get all items", Method::GET, &["items"])
            .send_query(&query)
            .await?
            .json()
    }

    /// Gets an item by its external ID.
    pub async fn get_by_id(&self, item_id: &str) -> Result<ItemResponse, Error> {
        self.client
            .scoped_request("get item", Method::GET, &["items", item_id])
            .send()
            .await?
            .json()
    }

    /// Creates an item and returns its external ID.
    pub async fn create(&self, item: &CreateItemRequest) -> Result<String, Error> {
        let item = CreateItemRequest {
            is_active: item.is_active.or(Some(true)),
            ..item.clone()
        };
        let created: Created = self
            .client
            .scoped_request("create item", Method::POST, &["items"])
            .send_json(&item)
            .await?
            .json()?;
        Ok(created.external_id)
    }

    /// Replaces an item.
    pub async fn update(&self, item_id: &str, item: &UpdateItemRequest) -> Result<(), Error> {
        self.client
            .scoped_request("update item", Method::PUT, &["items", item_id])
            .send_json(item)
            .await?;
        Ok(())
    }

    /// Changes only the given fields of an item.
    pub async fn patch(&self, item_id: &str, item: &PatchItemRequest) -> Result<(), Error> {
        self.client
            .scoped_request("patch item", Method::PATCH, &["items", item_id])
            .send_json(item)
            .await?;
        Ok(())
    }
}
