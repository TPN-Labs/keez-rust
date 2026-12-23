use rust_decimal::Decimal;
use serde::Deserialize;

use super::request::{DiscountType, Partner};
use crate::list::Page;
use crate::{MeasureUnit, PaymentType};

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
    /// Whether the place of supply is in Romania. Missing if it was not set. An
    /// [update](crate::InvoiceClient::update) without it clears it.
    pub supplier_location: Option<bool>,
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
    /// Type of the invoice-wide discount, if there is one.
    pub discount_type: Option<DiscountType>,
    /// Percentage of the invoice-wide discount, for [`DiscountType::Percent`].
    pub discount_percent: Option<Decimal>,
    /// Whether the discount applies to the net rather than the gross value.
    pub discount_value_on_net: Option<bool>,
    /// Discounted net value.
    pub discount_net_value: Option<Decimal>,
    /// Discounted VAT value.
    pub discount_vat_value: Option<Decimal>,
    /// Discounted gross value.
    pub discount_gross_value: Option<Decimal>,
}
