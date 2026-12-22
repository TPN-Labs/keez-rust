mod filter;
mod request;
mod response;

use reqwest::Method;

pub use self::filter::ItemFilterParams;
pub use self::request::{CreateItemRequest, PatchItemRequest, UpdateItemRequest};
pub use self::response::{AllItemsResponse, ItemResponse};
use crate::Error;
use crate::client::{Created, KeezClient};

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
