//! Async client for the [Keez](https://keez.ro) invoicing API.
//!
//! ```no_run
//! use keez_invoicing::{Environment, KeezClient};
//!
//! # async fn run() -> Result<(), keez_invoicing::Error> {
//! let client = KeezClient::new("APPLICATION_ID", "CLIENT_EID", "SECRET", Environment::Staging)?;
//! let invoices = client.invoices().get_all(None).await?;
//! println!("{} invoices", invoices.data.len());
//! # Ok(())
//! # }
//! ```

#![warn(missing_docs)]

mod auth;
mod client;
mod error;
mod http;
mod invoices;
mod items;
mod list;
mod nomenclature;
mod number;
mod types;
mod validate;

pub use client::{Environment, KeezClient, KeezClientBuilder};
pub use error::{ApiError, Error, ErrorDetail};
pub use invoices::{
    AllInvoicesResponse, DiscountType, InvoiceClient, InvoiceFilterParams, InvoiceItem,
    InvoiceLineItem, InvoiceRequest, InvoiceRequestV2, InvoiceResponse, Partner,
    SendInvoiceEmailParams, ShortInvoiceResponse,
};
pub use items::{
    AllItemsResponse, CreateItemRequest, ItemClient, ItemFilterParams, ItemResponse,
    PatchItemRequest, UpdateItemRequest,
};
pub use list::Page;
pub use nomenclature::{MeasureUnitResponse, NomenclatureClient, PaymentTypeResponse};
pub use rust_decimal::Decimal;
pub use types::{InvoiceStatus, ItemCategory, MeasureUnit, PaymentType};

/// Compiles the README examples as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
