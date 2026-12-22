mod filter;
mod request;
mod response;

use reqwest::Method;

pub use self::filter::ItemFilterParams;
pub use self::request::{CreateItemRequest, PatchItemRequest, UpdateItemRequest};
pub use self::response::{AllItemsResponse, ItemResponse};
use crate::Error;
use crate::client::{Created, KeezClient, Operation};
use crate::validate::path_id;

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
            .scoped_request(
                Operation {
                    name: "items.get_all",
                    failure: "Failed to get all items",
                },
                Method::GET,
                &["items"],
            )
            .send_query(&query)
            .await?
            .json()
    }

    /// Gets an item by its external ID.
    pub async fn get_by_id(&self, item_id: &str) -> Result<ItemResponse, Error> {
        self.client
            .scoped_request(
                Operation {
                    name: "items.get_by_id",
                    failure: "Failed to get item by ID",
                },
                Method::GET,
                &["items", path_id(item_id, "external ID")?],
            )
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
            .scoped_request(
                Operation {
                    name: "items.create",
                    failure: "Failed to create item",
                },
                Method::POST,
                &["items"],
            )
            .send_json(&item)
            .await?
            .json()?;
        Ok(created.external_id)
    }

    /// Replaces an item.
    pub async fn update(&self, item_id: &str, item: &UpdateItemRequest) -> Result<(), Error> {
        self.client
            .scoped_request(
                Operation {
                    name: "items.update",
                    failure: "Failed to update item",
                },
                Method::PUT,
                &["items", path_id(item_id, "external ID")?],
            )
            .send_json(item)
            .await?;
        Ok(())
    }

    /// Changes only the given fields of an item.
    pub async fn patch(&self, item_id: &str, item: &PatchItemRequest) -> Result<(), Error> {
        self.client
            .scoped_request(
                Operation {
                    name: "items.patch",
                    failure: "Failed to patch item",
                },
                Method::PATCH,
                &["items", path_id(item_id, "external ID")?],
            )
            .send_json(item)
            .await?;
        Ok(())
    }
}
