use chrono::Datelike;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::{MeasureUnit, PaymentType, number};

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

/// Recipients of an invoice email. Each must contain `@`.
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
