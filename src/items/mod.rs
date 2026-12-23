mod filter;
mod request;
mod response;

use futures_core::Stream;
use reqwest::Method;
use serde::Serialize;

pub use self::filter::{ItemFilterParams, ItemOrderProperty};
pub use self::request::{CreateItemRequest, PatchItemRequest, UpdateItemRequest};
pub use self::response::{AllItemsResponse, ItemResponse};
use crate::client::{KeezClient, Operation};
use crate::list::iterate;
use crate::validate::path_id;
use crate::{Error, MeasureUnit};

/// Item operations. Obtained from [`KeezClient::items`].
#[derive(Debug, Clone, Copy)]
pub struct ItemClient<'a> {
    pub(crate) client: &'a KeezClient,
}

impl<'a> ItemClient<'a> {
    /// Lists items, optionally filtered.
    pub async fn get_all(
        &self,
        params: Option<&ItemFilterParams>,
    ) -> Result<AllItemsResponse, Error> {
        let query = params
            .map(ItemFilterParams::query)
            .transpose()?
            .unwrap_or_default();
        let data: Vec<ItemResponse> = self
            .client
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
            .json()?;

        // Unlike invoices, items come as a bare array without paging details.
        let (offset, count) = params.map_or((None, None), |p| (p.offset, p.count));
        let first = u64::from(offset.unwrap_or(0));
        let len = data.len() as u64;
        Ok(AllItemsResponse {
            first: Some(first),
            last: len.checked_sub(1).map(|last| first + last),
            records_count: (offset.is_none() && count.is_none()).then_some(len),
            data,
        })
    }

    /// Iterates over the items, optionally filtered, reading them page by page.
    ///
    /// `page_size` is the number of items each request reads, 100 by default. A
    /// page is requested only when its rows are needed. `params.offset` is where
    /// the iteration starts, and `params.count` cannot be set. The stream ends
    /// after the first error.
    ///
    /// Pages are read by position, so items created or deleted in the meantime
    /// move the later pages: some can be skipped or returned twice. The same goes
    /// for changes that affect `params`: deactivating each item while iterating over
    /// the active ones skips some of them. Collect the stream before making such changes.
    ///
    /// Keez does not document how it sorts items with equal values, or without
    /// `params.order`, so a row could also move between pages by itself. End the order
    /// with a property that is unique, such as `Code` if every item has its own.
    ///
    /// ```no_run
    /// use futures_util::TryStreamExt;
    ///
    /// # async fn run(client: keez_invoicing::KeezClient) -> Result<(), keez_invoicing::Error> {
    /// let mut items = std::pin::pin!(client.items().iterate(None, None));
    /// while let Some(item) = items.try_next().await? {
    ///     println!("{}", item.external_id);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn iterate(
        &self,
        params: Option<&ItemFilterParams>,
        page_size: Option<u32>,
    ) -> impl Stream<Item = Result<ItemResponse, Error>> + Send + use<'a> {
        let items = *self;
        let params = params.cloned().unwrap_or_default();
        iterate(
            params.offset,
            params.count,
            page_size,
            move |offset, count| {
                let params = ItemFilterParams {
                    offset: Some(offset),
                    count: Some(count),
                    ..params.clone()
                };
                async move { items.get_all(Some(&params)).await }
            },
        )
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
        self.client
            .scoped_request(
                Operation {
                    name: "items.create",
                    failure: "Failed to create item",
                },
                Method::POST,
                &["items"],
            )
            .send_json(&active_by_default(item))
            .await?
            .created_id("Keez accepted the item but did not return its external ID")
    }

    /// Creates an item with an external ID of your choice, and returns that ID.
    ///
    /// Keez does this through its replace endpoint, so an existing item with that ID is
    /// overwritten.
    pub async fn create_with_id(
        &self,
        external_id: &str,
        item: &CreateItemRequest,
    ) -> Result<String, Error> {
        /// Keez's usage page asks for the ID in the body, the page of the endpoint for it in the URL.
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            external_id: &'a str,
            #[serde(flatten)]
            item: CreateItemRequest,
        }

        self.client
            .scoped_request(
                Operation {
                    name: "items.create_with_id",
                    failure: "Failed to create item",
                },
                Method::PUT,
                &["items", path_id(external_id, "external ID")?],
            )
            .send_json(&Body {
                external_id,
                item: active_by_default(item),
            })
            .await?;
        Ok(external_id.to_owned())
    }

    /// Replaces an item.
    ///
    /// Make sure that the ID exists: Keez documents creating items through the same endpoint, so
    /// an unknown ID may create an item instead of failing.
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

    /// Changes only the given fields of an item. At least one has to be set.
    ///
    /// Reads the item first, because Keez requires its current unit of measure. If that fails,
    /// the error's operation is `items.get_by_id`.
    pub async fn patch(&self, item_id: &str, item: &PatchItemRequest) -> Result<(), Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body<'a> {
            #[serde(flatten)]
            changes: &'a PatchItemRequest,
            measure_unit_id: MeasureUnit,
        }

        if *item == PatchItemRequest::default() {
            return Err(Error::validation(
                "The item patch contains no supported fields to change".to_owned(),
            ));
        }
        // Keez rejects a patch without a unit but ignores its value. Sending the current one
        // keeps the item unchanged even if Keez starts to apply it.
        let current = self.get_by_id(item_id).await?;
        self.client
            .scoped_request(
                Operation {
                    name: "items.patch",
                    failure: "Failed to patch item",
                },
                Method::PATCH,
                &["items", path_id(item_id, "external ID")?],
            )
            .send_json(&Body {
                changes: item,
                // Items without a unit need a placeholder.
                measure_unit_id: current.measure_unit_id.unwrap_or(MeasureUnit::Piece),
            })
            .await?;
        Ok(())
    }
}

fn active_by_default(item: &CreateItemRequest) -> CreateItemRequest {
    CreateItemRequest {
        is_active: item.is_active.or(Some(true)),
        ..item.clone()
    }
}
