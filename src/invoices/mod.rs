mod body;
mod filter;
mod request;
mod response;
mod validate;

use reqwest::Method;
use serde_json::json;

use self::body::InvoiceBody;
pub use self::filter::InvoiceFilterParams;
pub use self::request::{
    DiscountType, InvoiceLineItem, InvoicePartner, InvoiceRequestV2, InvoiceStorno, Partner,
    PartnerReference, SendInvoiceEmailParams,
};
pub use self::response::{AllInvoicesResponse, InvoiceItem, InvoiceResponse, ShortInvoiceResponse};
use self::validate::validate_invoice;
use crate::Error;
use crate::client::{Created, KeezClient, Operation};
use crate::http::DOWNLOAD_TIMEOUT;
use crate::validate::{path_id, require_id};

/// Invoice operations. Obtained from [`KeezClient::invoices`].
#[derive(Debug, Clone, Copy)]
pub struct InvoiceClient<'a> {
    pub(crate) client: &'a KeezClient,
}

impl InvoiceClient<'_> {
    /// Lists invoices, optionally filtered.
    pub async fn get_all(
        &self,
        params: Option<&InvoiceFilterParams>,
    ) -> Result<AllInvoicesResponse, Error> {
        let query = params.map(InvoiceFilterParams::query).unwrap_or_default();
        self.client
            .scoped_request(
                Operation {
                    name: "invoices.get_all",
                    failure: "Failed to get all invoices",
                },
                Method::GET,
                &["invoices"],
            )
            .send_query(&query)
            .await?
            .json()
    }

    /// Gets an invoice by its external ID.
    pub async fn get_by_id(&self, invoice_id: &str) -> Result<InvoiceResponse, Error> {
        self.client
            .scoped_request(
                Operation {
                    name: "invoices.get_by_id",
                    failure: "Failed to get invoice details",
                },
                Method::GET,
                &["invoices", path_id(invoice_id, "external ID")?],
            )
            .send()
            .await?
            .json()
    }

    /// Creates an invoice and returns its external ID.
    ///
    /// Fails with [`Error::Validation`], before anything is sent, if the invoice is one that
    /// Keez would reject.
    ///
    /// After a [network error](Error::Network), Keez may still have created the invoice. Set
    /// [`number`](InvoiceRequestV2::number) to make this safe to repeat.
    pub async fn create(&self, invoice: &InvoiceRequestV2) -> Result<String, Error> {
        validate_invoice(invoice)?;
        let created: Created = self
            .client
            .scoped_request(
                Operation {
                    name: "invoices.create",
                    failure: "Failed to create invoice",
                },
                Method::POST,
                &["invoices"],
            )
            .send_json(&InvoiceBody::from(invoice))
            .await?
            .json()?;
        Ok(created.external_id)
    }

    /// Replaces an invoice.
    ///
    /// Checks the invoice like [`create`](Self::create). An update without
    /// [`storno`](InvoiceRequestV2::storno) or
    /// [`supplier_location`](InvoiceRequestV2::supplier_location) clears them.
    pub async fn update(&self, invoice_id: &str, invoice: &InvoiceRequestV2) -> Result<(), Error> {
        let invoice_id = path_id(invoice_id, "external ID")?;
        validate_invoice(invoice)?;
        self.client
            .scoped_request(
                Operation {
                    name: "invoices.update",
                    failure: "Failed to update invoice",
                },
                Method::PUT,
                &["invoices", invoice_id],
            )
            .send_json(&InvoiceBody::from(invoice))
            .await?;
        Ok(())
    }

    /// Deletes an invoice.
    pub async fn delete(&self, invoice_id: &str) -> Result<(), Error> {
        self.client
            .scoped_request(
                Operation {
                    name: "invoices.delete",
                    failure: "Failed to delete invoice",
                },
                Method::DELETE,
                &["invoices"],
            )
            .send_json(&json!({ "externalId": require_id(invoice_id, "external ID")? }))
            .await?;
        Ok(())
    }

    /// Validates an invoice, turning a draft into a final invoice.
    pub async fn validate(&self, invoice_id: &str) -> Result<(), Error> {
        self.client
            .scoped_request(
                Operation {
                    name: "invoices.validate",
                    failure: "Failed to validate invoice",
                },
                Method::POST,
                &["invoices", "valid"],
            )
            .send_json(&json!({ "externalId": require_id(invoice_id, "external ID")? }))
            .await?;
        Ok(())
    }

    /// Cancels an invoice.
    pub async fn cancel(&self, invoice_id: &str) -> Result<(), Error> {
        self.client
            .scoped_request(
                Operation {
                    name: "invoices.cancel",
                    failure: "Failed to cancel invoice",
                },
                Method::POST,
                &["invoices", "canceled"],
            )
            .send_json(&json!({ "externalId": require_id(invoice_id, "external ID")? }))
            .await?;
        Ok(())
    }

    /// Submits a validated invoice to eFactura.
    ///
    /// Returns the upload index (or, failing that, the external ID) if Keez
    /// includes one in its response.
    pub async fn submit_efactura(&self, invoice_id: &str) -> Result<Option<String>, Error> {
        let reply = self
            .client
            .scoped_request(
                Operation {
                    name: "invoices.submit_efactura",
                    failure: "Failed to submit invoice to eFactura",
                },
                Method::POST,
                &["invoices", "efactura", "submitted"],
            )
            .send_json(&json!({ "externalId": require_id(invoice_id, "external ID")? }))
            .await?;
        // The submission went through at this point; an unexpected body is not a failure.
        let body: serde_json::Value = serde_json::from_slice(&reply.body).unwrap_or_default();
        Ok(["uploadIndex", "externalId"]
            .iter()
            .find_map(|key| match &body[key] {
                serde_json::Value::String(id) if !id.is_empty() => Some(id.clone()),
                serde_json::Value::Number(id) => Some(id.to_string()),
                _ => None,
            }))
    }

    /// Emails an invoice.
    ///
    /// `recipients` is an address, or a [`SendInvoiceEmailParams`] with CC and BCC.
    pub async fn send_email(
        &self,
        recipients: impl Into<SendInvoiceEmailParams>,
        invoice_id: &str,
    ) -> Result<(), Error> {
        let invoice_id = require_id(invoice_id, "external ID")?;
        let params = recipients.into();
        let mut recipients = json!({ "to": params.to });
        if !params.cc.is_empty() {
            recipients["cc"] = params.cc.join(",").into();
        }
        if !params.bcc.is_empty() {
            recipients["bcc"] = params.bcc.join(",").into();
        }
        // Unlike the others, this endpoint is not scoped to a client.
        self.client
            .request(
                Operation {
                    name: "invoices.send_email",
                    failure: "Failed to send invoice email",
                },
                Method::POST,
                &["invoices", "delivery"],
            )
            .send_json(&json!({
                "invoiceExternalId": invoice_id,
                "info": [{
                    "deliveryMethod": "Email",
                    "representationType": "Attachment",
                    "recipients": recipients,
                }],
            }))
            .await?;
        Ok(())
    }

    /// Downloads an invoice as PDF.
    pub async fn download_pdf(&self, invoice_id: &str) -> Result<Vec<u8>, Error> {
        let reply = self
            .client
            .scoped_request(
                Operation {
                    name: "invoices.download_pdf",
                    failure: "Failed to download invoice PDF",
                },
                Method::GET,
                &["invoices", path_id(invoice_id, "external ID")?, "pdf"],
            )
            .timeout(DOWNLOAD_TIMEOUT)
            .send()
            .await?;
        Ok(reply.body)
    }
}
