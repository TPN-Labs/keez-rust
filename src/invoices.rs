use chrono::Datelike;
use reqwest::Method;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::client::{Created, KeezClient};
use crate::http::DOWNLOAD_TIMEOUT;
use crate::list::{Page, query};
use crate::{Error, MeasureUnit, PaymentType, number};

/// The customer on an invoice.
///
/// Keez needs different fields for companies and individuals; see its
/// [partner model](https://app.keez.ro/help/api/data_models_partner.html).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Partner {
    /// `true` for a company, `false` for an individual.
    pub is_legal_person: bool,
    /// Name of the company or individual.
    pub partner_name: String,
    /// CUI without the `RO` prefix (companies) or CNP (individuals).
    ///
    /// Individuals need either this or `address_details`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identification_number: Option<String>,
    /// Trade register number, for companies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registration_number: Option<String>,
    /// VAT prefix, for companies: `RO` for a Romanian VAT payer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tax_attribute: Option<String>,
    /// ISO 3166 alpha-2 country code, e.g. `RO`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country_code: Option<String>,
    /// Country name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country_name: Option<String>,
    /// County code, e.g. `RO-B`. Required for Romania.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub county_code: Option<String>,
    /// County name. Required for Romania.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub county_name: Option<String>,
    /// City name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city_name: Option<String>,
    /// Street address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address_details: Option<String>,
}

/// How a discount is expressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiscountType {
    /// A percentage.
    Percent,
    /// A fixed amount.
    Value,
}

/// A line of an [`InvoiceRequestV2`].
///
/// Amounts are in RON. On a foreign currency invoice, also fill in the
/// `*_currency` fields with the amounts in the invoice's currency.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceLineItem {
    /// External ID of the item.
    pub item_external_id: String,
    /// Description shown on the line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_description: Option<String>,
    /// Unit of measure.
    pub measure_unit_id: MeasureUnit,
    /// Quantity.
    #[serde(serialize_with = "number::serialize")]
    pub quantity: Decimal,
    /// Unit price.
    #[serde(serialize_with = "number::serialize")]
    pub unit_price: Decimal,
    /// VAT percentage.
    #[serde(serialize_with = "number::serialize")]
    pub vat_percent: Decimal,
    /// Net amount before discount.
    #[serde(serialize_with = "number::serialize")]
    pub original_net_amount: Decimal,
    /// VAT amount before discount.
    #[serde(serialize_with = "number::serialize")]
    pub original_vat_amount: Decimal,
    /// Net amount after discount.
    #[serde(serialize_with = "number::serialize")]
    pub net_amount: Decimal,
    /// VAT amount after discount.
    #[serde(serialize_with = "number::serialize")]
    pub vat_amount: Decimal,
    /// Gross amount: net plus VAT.
    #[serde(serialize_with = "number::serialize")]
    pub gross_amount: Decimal,
    /// Excise amount.
    #[serde(serialize_with = "number::serialize")]
    pub excise_amount: Decimal,
    /// Discount type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discount_type: Option<DiscountType>,
    /// Discount percentage, for [`DiscountType::Percent`].
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub discount_percent: Option<Decimal>,
    /// Whether the discount applies to the net rather than the gross value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discount_value_on_net: Option<bool>,
    /// Discounted net value.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub discount_net_value: Option<Decimal>,
    /// Discounted VAT value.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub discount_vat_value: Option<Decimal>,
    /// Discounted gross value.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub discount_gross_value: Option<Decimal>,
    /// Unit price in the invoice's currency. Defaults to `unit_price` on RON invoices.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub unit_price_currency: Option<Decimal>,
    /// `original_net_amount` in the invoice's currency.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub original_net_amount_currency: Option<Decimal>,
    /// `original_vat_amount` in the invoice's currency.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub original_vat_amount_currency: Option<Decimal>,
    /// `net_amount` in the invoice's currency.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub net_amount_currency: Option<Decimal>,
    /// `vat_amount` in the invoice's currency.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub vat_amount_currency: Option<Decimal>,
    /// `gross_amount` in the invoice's currency.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub gross_amount_currency: Option<Decimal>,
    /// `excise_amount` in the invoice's currency.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub excise_amount_currency: Option<Decimal>,
    /// `discount_net_value` in the invoice's currency.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub discount_net_value_currency: Option<Decimal>,
    /// `discount_vat_value` in the invoice's currency.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub discount_vat_value_currency: Option<Decimal>,
    /// `discount_gross_value` in the invoice's currency.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub discount_gross_value_currency: Option<Decimal>,
}

/// An invoice with any number of lines.
///
/// The invoice's totals are computed by adding up its lines.
#[derive(Debug, Clone, PartialEq)]
pub struct InvoiceRequestV2 {
    /// Invoice series, without spaces.
    pub series: String,
    /// Invoice number. Only needed for the first invoice of a series; Keez
    /// assigns the following ones.
    pub number: Option<u64>,
    /// Invoice date, as `YYYYMMDD`.
    pub document_date: u32,
    /// Due date, as `YYYYMMDD`. Cannot precede `document_date`.
    pub due_date: u32,
    /// ISO 4217 currency code, e.g. `RON`.
    pub currency_code: String,
    /// Exchange rate to RON. Required for other currencies.
    pub exchange_rate: Option<Decimal>,
    /// How the invoice is paid.
    pub payment_type: PaymentType,
    /// The customer.
    pub partner: Partner,
    /// Invoice lines.
    pub items: Vec<InvoiceLineItem>,
    /// Whether VAT is due on collection (TVA la încasare).
    pub vat_on_collection: bool,
    /// Comments shown on the invoice.
    pub comments: Option<String>,
}

/// A single-item invoice, kept for parity with `keez-node`.
///
/// Prefer [`InvoiceRequestV2`], which supports multiple lines, discounts and
/// foreign currencies.
#[derive(Debug, Clone, PartialEq)]
pub struct InvoiceRequest {
    /// Invoice series, without spaces.
    pub series: String,
    /// Invoice date, as `YYYYMMDD`. Defaults to today.
    pub document_date: Option<u32>,
    /// Due date, as `YYYYMMDD`. Defaults to today.
    pub due_date: Option<u32>,
    /// ISO 4217 currency code, e.g. `RON`.
    pub currency_code: String,
    /// How the invoice is paid.
    pub payment_type: PaymentType,
    /// The customer.
    pub partner: Partner,
    /// External ID of the item.
    pub item_id: String,
    /// Unit of measure. Defaults to [`MeasureUnit::Piece`].
    pub measure_unit_id: Option<MeasureUnit>,
    /// Quantity. Defaults to 1.
    pub quantity: Option<Decimal>,
    /// Unit price.
    pub unit_price: Decimal,
    /// Unit price in the invoice's currency. Defaults to `unit_price`.
    pub unit_price_currency: Option<Decimal>,
    /// VAT percentage.
    pub vat_percent: Decimal,
    /// Net amount before discount.
    pub original_net_amount: Decimal,
    /// VAT amount before discount.
    pub original_vat_amount: Decimal,
    /// Net amount.
    pub net_amount: Decimal,
    /// VAT amount.
    pub vat_amount: Decimal,
    /// Gross amount.
    pub gross_amount: Decimal,
    /// Excise amount. Defaults to 0.
    pub excise_amount: Option<Decimal>,
    /// Whether VAT is due on collection (TVA la încasare).
    pub vat_on_collection: bool,
}

fn today() -> u32 {
    let today = chrono::Local::now().date_naive();
    today.year().unsigned_abs() * 10_000 + today.month() * 100 + today.day()
}

impl From<&InvoiceRequest> for InvoiceRequestV2 {
    fn from(invoice: &InvoiceRequest) -> Self {
        let excise_amount = invoice.excise_amount.unwrap_or_default();
        Self {
            series: invoice.series.clone(),
            number: None,
            document_date: invoice.document_date.unwrap_or_else(today),
            due_date: invoice.due_date.unwrap_or_else(today),
            currency_code: invoice.currency_code.clone(),
            exchange_rate: None,
            payment_type: invoice.payment_type,
            partner: invoice.partner.clone(),
            items: vec![InvoiceLineItem {
                item_external_id: invoice.item_id.clone(),
                measure_unit_id: invoice.measure_unit_id.unwrap_or_default(),
                quantity: invoice.quantity.unwrap_or(Decimal::ONE),
                unit_price: invoice.unit_price,
                unit_price_currency: invoice.unit_price_currency.or(Some(invoice.unit_price)),
                vat_percent: invoice.vat_percent,
                original_net_amount: invoice.original_net_amount,
                original_net_amount_currency: Some(invoice.original_net_amount),
                original_vat_amount: invoice.original_vat_amount,
                original_vat_amount_currency: Some(invoice.original_vat_amount),
                net_amount: invoice.net_amount,
                net_amount_currency: Some(invoice.net_amount),
                vat_amount: invoice.vat_amount,
                vat_amount_currency: Some(invoice.vat_amount),
                gross_amount: invoice.gross_amount,
                gross_amount_currency: Some(invoice.gross_amount),
                excise_amount,
                excise_amount_currency: Some(excise_amount),
                ..Default::default()
            }],
            vat_on_collection: invoice.vat_on_collection,
            comments: None,
        }
    }
}

impl From<&InvoiceRequestV2> for InvoiceRequestV2 {
    fn from(invoice: &InvoiceRequestV2) -> Self {
        invoice.clone()
    }
}

/// Invoice as Keez expects it: the header, its totals, and the lines.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InvoiceBody {
    series: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    number: Option<u64>,
    document_date: u32,
    due_date: u32,
    currency_code: String,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    exchange_rate: Option<Decimal>,
    payment_type_id: PaymentType,
    vat_on_collection: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    comments: Option<String>,
    partner: Partner,
    #[serde(flatten)]
    totals: Totals,
    invoice_details: Vec<InvoiceLineItem>,
}

macro_rules! totals {
    (required: $($required:ident)*; optional: $($optional:ident)*; currency: $($currency:ident)*;) => {
        /// Invoice totals, named like the line amounts they add up.
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Totals {
            $(#[serde(serialize_with = "number::serialize")]
            $required: Decimal,)*
            $(#[serde(skip_serializing_if = "Option::is_none", serialize_with = "number::option::serialize")]
            $optional: Option<Decimal>,)*
            $(#[serde(skip_serializing_if = "Option::is_none", serialize_with = "number::option::serialize")]
            $currency: Option<Decimal>,)*
            #[serde(skip_serializing_if = "Option::is_none")]
            discount_value_on_net: Option<bool>,
        }

        impl Totals {
            fn of(lines: &[InvoiceLineItem]) -> Self {
                Self {
                    $($required: lines.iter().map(|line| line.$required).sum(),)*
                    // Lines without a discount count as zero.
                    $($optional: lines
                        .iter()
                        .filter_map(|line| line.$optional)
                        .reduce(|a, b| a + b),)*
                    // A partial sum would be wrong, so every line must have the amount.
                    $($currency: if lines.is_empty() {
                        None
                    } else {
                        lines.iter().map(|line| line.$currency).sum()
                    },)*
                    discount_value_on_net: common_discount_basis(lines),
                }
            }
        }
    };
}

totals! {
    required: original_net_amount original_vat_amount net_amount vat_amount gross_amount excise_amount;
    optional: discount_net_value discount_vat_value discount_gross_value
        discount_net_value_currency discount_vat_value_currency discount_gross_value_currency;
    currency: original_net_amount_currency original_vat_amount_currency
        net_amount_currency vat_amount_currency gross_amount_currency excise_amount_currency;
}

/// The discount basis shared by all discounted lines, if they agree on one.
fn common_discount_basis(lines: &[InvoiceLineItem]) -> Option<bool> {
    let mut bases = lines.iter().filter_map(|line| line.discount_value_on_net);
    let first = bases.next()?;
    bases.all(|basis| basis == first).then_some(first)
}

impl From<InvoiceRequestV2> for InvoiceBody {
    fn from(invoice: InvoiceRequestV2) -> Self {
        let mut lines = invoice.items;
        if invoice.currency_code == "RON" {
            for line in &mut lines {
                line.unit_price_currency.get_or_insert(line.unit_price);
            }
        }
        Self {
            series: invoice.series,
            number: invoice.number,
            document_date: invoice.document_date,
            due_date: invoice.due_date,
            currency_code: invoice.currency_code,
            exchange_rate: invoice.exchange_rate,
            payment_type_id: invoice.payment_type,
            vat_on_collection: invoice.vat_on_collection,
            comments: invoice.comments,
            partner: invoice.partner,
            totals: Totals::of(&lines),
            invoice_details: lines,
        }
    }
}

/// Recipients of an invoice email.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SendInvoiceEmailParams {
    /// Primary recipient.
    pub to: String,
    /// CC recipients.
    pub cc: Vec<String>,
    /// BCC recipients.
    pub bcc: Vec<String>,
}

impl From<&str> for SendInvoiceEmailParams {
    fn from(to: &str) -> Self {
        to.to_owned().into()
    }
}

impl From<String> for SendInvoiceEmailParams {
    fn from(to: String) -> Self {
        Self {
            to,
            ..Default::default()
        }
    }
}

/// An invoice, as returned in lists.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ShortInvoiceResponse {
    /// Keez identifier.
    pub external_id: String,
    /// Invoice series.
    pub series: String,
    /// Invoice number.
    pub number: Option<u64>,
    /// Invoice date, as `YYYYMMDD`.
    pub document_date: u32,
    /// Due date, as `YYYYMMDD`.
    pub due_date: Option<u32>,
    /// `Draft`, `Valid` or `Cancelled`.
    pub status: String,
    /// Whether this is a reversal (storno) invoice.
    pub is_storno: Option<bool>,
    /// Client name.
    pub client_name: Option<String>,
    /// Partner name.
    pub partner_name: Option<String>,
    /// ISO 4217 currency code.
    pub currency_code: String,
    /// Reference currency code.
    pub reference_currency_code: Option<String>,
    /// Net amount in RON.
    pub net_amount: Option<Decimal>,
    /// VAT amount in RON.
    pub vat_amount: Option<Decimal>,
    /// Gross amount in RON.
    pub gross_amount: Option<Decimal>,
    /// Net amount in the invoice's currency.
    pub net_amount_currency: Option<Decimal>,
    /// VAT amount in the invoice's currency.
    pub vat_amount_currency: Option<Decimal>,
    /// Gross amount in the invoice's currency.
    pub gross_amount_currency: Option<Decimal>,
}

/// A page of invoices.
pub type AllInvoicesResponse = Page<ShortInvoiceResponse>;

/// A line of an [`InvoiceResponse`].
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct InvoiceItem {
    /// External ID of the item.
    pub item_external_id: String,
    /// Item name.
    pub item_name: Option<String>,
    /// Item code.
    pub item_code: Option<String>,
    /// Item description.
    pub item_description: Option<String>,
    /// Unit of measure.
    pub measure_unit_id: Option<MeasureUnit>,
    /// Quantity.
    pub quantity: Decimal,
    /// Unit price.
    pub unit_price: Decimal,
    /// VAT percentage.
    pub vat_percent: Option<Decimal>,
    /// Net amount before discount.
    pub original_net_amount: Option<Decimal>,
    /// VAT amount before discount.
    pub original_vat_amount: Option<Decimal>,
    /// Net amount after discount.
    pub net_amount: Decimal,
    /// VAT amount after discount.
    pub vat_amount: Decimal,
    /// Gross amount after discount.
    pub gross_amount: Decimal,
    /// Excise amount.
    pub excise_amount: Option<Decimal>,
    /// Whether the discount applies to the net rather than the gross value.
    pub discount_value_on_net: Option<bool>,
    /// Discounted net value.
    pub discount_net_value: Option<Decimal>,
    /// Discounted VAT value.
    pub discount_vat_value: Option<Decimal>,
    /// Discounted gross value.
    pub discount_gross_value: Option<Decimal>,
    /// UN/ECE unit of measure code.
    pub un_measure_unit: Option<String>,
    /// UN/ECE VAT category code.
    pub un_vat_category: Option<String>,
    /// VAT exemption reason.
    pub un_vat_exemption_reason: Option<String>,
}

/// An invoice stored in Keez.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct InvoiceResponse {
    /// Keez identifier.
    pub external_id: Option<String>,
    /// Invoice series.
    pub series: String,
    /// Invoice number.
    pub number: Option<u64>,
    /// `Draft`, `Valid` or `Cancelled`.
    pub status: Option<String>,
    /// Invoice date, as `YYYYMMDD`.
    pub document_date: u32,
    /// Due date, as `YYYYMMDD`.
    pub due_date: Option<u32>,
    /// ISO 4217 currency code.
    pub currency_code: String,
    /// Reference currency code.
    pub reference_currency_code: Option<String>,
    /// Exchange rate to RON.
    pub exchange_rate: Option<Decimal>,
    /// How the invoice is paid.
    pub payment_type_id: Option<PaymentType>,
    /// Whether VAT is due on collection (TVA la încasare).
    pub vat_on_collection: Option<bool>,
    /// Comments shown on the invoice.
    pub comments: Option<String>,
    /// The customer.
    pub partner: Partner,
    /// Invoice lines.
    #[serde(rename = "invoiceDetails")]
    pub items: Vec<InvoiceItem>,
    /// Net amount before discount.
    pub original_net_amount: Option<Decimal>,
    /// VAT amount before discount.
    pub original_vat_amount: Option<Decimal>,
    /// Net amount after discount.
    pub net_amount: Decimal,
    /// VAT amount after discount.
    pub vat_amount: Decimal,
    /// Gross amount after discount.
    pub gross_amount: Decimal,
    /// Excise amount.
    pub excise_amount: Option<Decimal>,
    /// Whether the discount applies to the net rather than the gross value.
    pub discount_value_on_net: Option<bool>,
    /// Discounted net value.
    pub discount_net_value: Option<Decimal>,
    /// Discounted VAT value.
    pub discount_vat_value: Option<Decimal>,
    /// Discounted gross value.
    pub discount_gross_value: Option<Decimal>,
}

/// Filters for [`InvoiceClient::get_all`]. Conditions are combined with AND.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvoiceFilterParams {
    /// Position of the first record to return, starting at 0.
    pub offset: Option<u32>,
    /// Number of records to return. Keez returns all of them by default.
    pub count: Option<u32>,
    /// `Draft`, `Valid` or `Cancelled`.
    pub status: Option<String>,
    /// Earliest invoice date, as `YYYYMMDD`.
    pub from_date: Option<u32>,
    /// Latest invoice date, as `YYYYMMDD`.
    pub to_date: Option<u32>,
    /// Exact series.
    pub series: Option<String>,
    /// Text the partner name must contain.
    pub partner_name: Option<String>,
}

impl InvoiceFilterParams {
    fn query(&self) -> Vec<(&'static str, String)> {
        query(
            self.offset,
            self.count,
            &[
                ("status", self.status.clone()),
                ("documentDate[gte]", self.from_date.map(|d| d.to_string())),
                ("documentDate[lte]", self.to_date.map(|d| d.to_string())),
                ("series", self.series.clone()),
                ("partnerName[like]", self.partner_name.clone()),
            ],
        )
    }
}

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
            .scoped_request("get all invoices", Method::GET, &["invoices"])
            .send_query(&query)
            .await?
            .json()
    }

    /// Gets an invoice by its external ID.
    pub async fn get_by_id(&self, invoice_id: &str) -> Result<InvoiceResponse, Error> {
        self.client
            .scoped_request("get invoice", Method::GET, &["invoices", invoice_id])
            .send()
            .await?
            .json()
    }

    /// Creates an invoice and returns its external ID.
    ///
    /// Accepts both `&InvoiceRequestV2` and the single-item `&InvoiceRequest`.
    pub async fn create(&self, invoice: impl Into<InvoiceRequestV2>) -> Result<String, Error> {
        let created: Created = self
            .client
            .scoped_request("create invoice", Method::POST, &["invoices"])
            .send_json(&InvoiceBody::from(invoice.into()))
            .await?
            .json()?;
        Ok(created.external_id)
    }

    /// Replaces an invoice.
    pub async fn update(&self, invoice_id: &str, invoice: &InvoiceRequestV2) -> Result<(), Error> {
        self.client
            .scoped_request("update invoice", Method::PUT, &["invoices", invoice_id])
            .send_json(&InvoiceBody::from(invoice.clone()))
            .await?;
        Ok(())
    }

    /// Deletes an invoice.
    pub async fn delete(&self, invoice_id: &str) -> Result<(), Error> {
        self.client
            .scoped_request("delete invoice", Method::DELETE, &["invoices"])
            .send_json(&json!({ "externalId": invoice_id }))
            .await?;
        Ok(())
    }

    /// Validates an invoice, turning a draft into a final invoice.
    pub async fn validate(&self, invoice_id: &str) -> Result<(), Error> {
        self.client
            .scoped_request("validate invoice", Method::POST, &["invoices", "valid"])
            .send_json(&json!({ "externalId": invoice_id }))
            .await?;
        Ok(())
    }

    /// Cancels an invoice.
    pub async fn cancel(&self, invoice_id: &str) -> Result<(), Error> {
        self.client
            .scoped_request("cancel invoice", Method::POST, &["invoices", "canceled"])
            .send_json(&json!({ "externalId": invoice_id }))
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
                "submit invoice to eFactura",
                Method::POST,
                &["invoices", "efactura", "submitted"],
            )
            .send_json(&json!({ "externalId": invoice_id }))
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
                "send invoice email",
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
                "download invoice PDF",
                Method::GET,
                &["invoices", invoice_id, "pdf"],
            )
            .timeout(DOWNLOAD_TIMEOUT)
            .send()
            .await?;
        Ok(reply.body)
    }
}
