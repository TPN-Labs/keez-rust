use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};

use super::request::{DiscountType, InvoiceStorno, Partner};
use crate::list::Page;
use crate::{MeasureUnit, PaymentType};

/// An invoice, as returned in lists.
///
/// The amounts are in [`currency_code`](Self::currency_code). Lists never have the
/// `*_currency` amounts, although the Keez docs name them: read the single invoice with
/// [`get_by_id`](crate::InvoiceClient::get_by_id) for those.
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
    /// `Draft`, `Valid` or `Canceled`.
    pub status: String,
    /// Whether this is a reversal (storno) invoice: `true` on those, and often missing on
    /// others.
    pub is_storno: Option<bool>,
    /// Client name.
    pub client_name: Option<String>,
    /// Partner name.
    pub partner_name: Option<String>,
    /// ISO 4217 currency code.
    pub currency_code: String,
    /// Reference currency code.
    pub reference_currency_code: Option<String>,
    /// Net amount.
    pub net_amount: Option<Decimal>,
    /// VAT amount.
    pub vat_amount: Option<Decimal>,
    /// Gross amount.
    pub gross_amount: Option<Decimal>,
    /// Amount still to be paid. Returned by Keez, but not in its docs.
    pub remaining_amount: Option<Decimal>,
    /// Never returned in lists. See [`InvoiceResponse::net_amount_currency`].
    pub net_amount_currency: Option<Decimal>,
    /// Never returned in lists. See [`InvoiceResponse::vat_amount_currency`].
    pub vat_amount_currency: Option<Decimal>,
    /// Never returned in lists. See [`InvoiceResponse::gross_amount_currency`].
    pub gross_amount_currency: Option<Decimal>,
}

/// A page of invoices.
pub type AllInvoicesResponse = Page<ShortInvoiceResponse>;

/// A line of an [`InvoiceResponse`].
///
/// The amounts are in the invoice's [`currency_code`](InvoiceResponse::currency_code), and the
/// `*_currency` ones in its
/// [`reference_currency_code`](InvoiceResponse::reference_currency_code). Keez leaves the latter
/// out on invoices with a single currency.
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
    /// Type of the discount, if there is one.
    pub discount_type: Option<DiscountType>,
    /// Discount percentage, for [`DiscountType::Percent`].
    pub discount_percent: Option<Decimal>,
    /// Whether the discount applies to the net rather than the gross value.
    pub discount_value_on_net: Option<bool>,
    /// Discounted net value.
    pub discount_net_value: Option<Decimal>,
    /// Discounted VAT value.
    pub discount_vat_value: Option<Decimal>,
    /// Discounted gross value.
    pub discount_gross_value: Option<Decimal>,
    /// `unit_price` in the reference currency.
    pub unit_price_currency: Option<Decimal>,
    /// `original_net_amount` in the reference currency.
    pub original_net_amount_currency: Option<Decimal>,
    /// `original_vat_amount` in the reference currency.
    pub original_vat_amount_currency: Option<Decimal>,
    /// `net_amount` in the reference currency.
    pub net_amount_currency: Option<Decimal>,
    /// `vat_amount` in the reference currency.
    pub vat_amount_currency: Option<Decimal>,
    /// `gross_amount` in the reference currency.
    pub gross_amount_currency: Option<Decimal>,
    /// `excise_amount` in the reference currency.
    pub excise_amount_currency: Option<Decimal>,
    /// `discount_net_value` in the reference currency.
    pub discount_net_value_currency: Option<Decimal>,
    /// `discount_gross_value` in the reference currency.
    pub discount_gross_value_currency: Option<Decimal>,
    /// `discount_vat_value` in the reference currency.
    pub discount_vat_value_currency: Option<Decimal>,
    /// UN/ECE unit of measure code.
    pub un_measure_unit: Option<String>,
    /// UN/ECE VAT category code.
    pub un_vat_category: Option<String>,
    /// VAT exemption reason.
    pub un_vat_exemption_reason: Option<String>,
}

/// An invoice stored in Keez.
///
/// The amounts are in [`currency_code`](Self::currency_code), and the `*_currency` ones in
/// [`reference_currency_code`](Self::reference_currency_code). Keez leaves the latter out on
/// invoices with a single currency.
///
/// To send a fetched invoice back:
///
/// - Set [`storno`](crate::InvoiceRequestV2::storno) again on every
///   [update](crate::InvoiceClient::update) of a storno invoice. Keez does not return it, and an
///   update without it removes the reference to the reversed invoice.
/// - To create a new invoice from a fetched one, leave out its
///   [`number`](crate::InvoiceRequestV2::number). Otherwise the copy asks for a number that is
///   already in use.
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
    /// `Draft`, `Valid` or `Canceled`.
    pub status: Option<String>,
    /// Invoice date, as `YYYYMMDD`.
    pub document_date: u32,
    /// Due date, as `YYYYMMDD`.
    pub due_date: Option<u32>,
    /// ISO 4217 currency code.
    pub currency_code: String,
    /// Currency of the `*_currency` amounts. The same as `currency_code` on invoices with a
    /// single currency.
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
    /// Amount still to be paid. Returned by Keez, but not in its docs.
    pub remaining_amount: Option<Decimal>,
    /// Excise amount.
    pub excise_amount: Option<Decimal>,
    /// Returned by Keez, but not in its docs.
    pub excise_amount_local: Option<Decimal>,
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
    /// `original_net_amount` in the reference currency.
    pub original_net_amount_currency: Option<Decimal>,
    /// `original_vat_amount` in the reference currency.
    pub original_vat_amount_currency: Option<Decimal>,
    /// `net_amount` in the reference currency.
    pub net_amount_currency: Option<Decimal>,
    /// `vat_amount` in the reference currency.
    pub vat_amount_currency: Option<Decimal>,
    /// `gross_amount` in the reference currency.
    pub gross_amount_currency: Option<Decimal>,
    /// `excise_amount` in the reference currency.
    pub excise_amount_currency: Option<Decimal>,
    /// `discount_net_value` in the reference currency.
    pub discount_net_value_currency: Option<Decimal>,
    /// `discount_gross_value` in the reference currency.
    pub discount_gross_value_currency: Option<Decimal>,
    /// `discount_vat_value` in the reference currency.
    pub discount_vat_value_currency: Option<Decimal>,
    /// The invoice that this one reverses. In the Keez docs, but not seen in responses, not even
    /// for storno invoices. `None` too if Keez sends a reference without a series, number or date.
    #[serde(default, deserialize_with = "usable_storno")]
    pub storno: Option<InvoiceStorno>,
}

/// Its format in responses is unknown, so an unexpected one must not make the invoice unreadable.
fn usable_storno<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<InvoiceStorno>, D::Error> {
    let storno = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(storno).ok())
}
