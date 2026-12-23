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
    /// Identifier of a partner that already exists in Keez, which rejects one it does not
    /// know. The API does not return these identifiers. See [`InvoicePartner::existing`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_id: Option<String>,
    /// `true` for a company, `false` for an individual.
    pub is_legal_person: bool,
    /// Name of the company or individual.
    pub partner_name: String,
    /// CUI without the `RO` prefix (companies) or CNP (individuals).
    ///
    /// Keep the country code of a foreign company, e.g. `FR12345678901`.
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
    /// Street address. Required for individuals, unless `external_id` is set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address_details: Option<String>,
}

/// A partner that already exists in Keez, which needs no other details.
///
/// Keez rejects an identifier it does not know, and the API does not return partner
/// identifiers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartnerReference {
    /// Identifier of the partner in Keez.
    pub external_id: String,
}

/// The customer on an [`InvoiceRequestV2`]: an existing partner, or the details of one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
// An invoice has one partner, so boxing it would save nothing worth the inconvenience.
#[allow(clippy::large_enum_variant)]
pub enum InvoicePartner {
    /// A partner that already exists in Keez.
    Reference(PartnerReference),
    /// The details of the partner.
    Details(Partner),
}

impl InvoicePartner {
    /// The partner with this identifier in Keez. See [`PartnerReference`].
    pub fn existing(id: impl Into<String>) -> Self {
        Self::Reference(PartnerReference {
            external_id: id.into(),
        })
    }
}

impl From<Partner> for InvoicePartner {
    fn from(partner: Partner) -> Self {
        Self::Details(partner)
    }
}

impl From<PartnerReference> for InvoicePartner {
    fn from(partner: PartnerReference) -> Self {
        Self::Reference(partner)
    }
}

/// The invoice that a storno invoice reverses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceStorno {
    /// Series of the reversed invoice.
    pub series: String,
    /// Number of the reversed invoice.
    pub number: u64,
    /// Date of the reversed invoice, as `YYYYMMDD`.
    pub date: u32,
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
/// The amounts are in the invoice's [`currency_code`](InvoiceRequestV2::currency_code), which
/// is what Keez bills them in. The `*_currency` fields hold the same amounts in the
/// [`reference_currency_code`](InvoiceRequestV2::reference_currency_code), and are only sent
/// when the invoice has two currencies. Amounts are rounded to 2 decimals, half away from
/// zero, when they are sent.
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
    /// Unit price in the reference currency. Required when the invoice has two currencies.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub unit_price_currency: Option<Decimal>,
    /// `original_net_amount` in the reference currency. Required when the invoice has two
    /// currencies.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub original_net_amount_currency: Option<Decimal>,
    /// `original_vat_amount` in the reference currency. Required when the invoice has two
    /// currencies.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub original_vat_amount_currency: Option<Decimal>,
    /// `net_amount` in the reference currency. Required when the invoice has two
    /// currencies.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub net_amount_currency: Option<Decimal>,
    /// `vat_amount` in the reference currency. Required when the invoice has two
    /// currencies.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub vat_amount_currency: Option<Decimal>,
    /// `gross_amount` in the reference currency. Required when the invoice has two
    /// currencies.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub gross_amount_currency: Option<Decimal>,
    /// `excise_amount` in the reference currency. Required when the invoice has two
    /// currencies and `excise_amount` is not 0.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub excise_amount_currency: Option<Decimal>,
    /// `discount_net_value` in the reference currency. Required when the invoice has two
    /// currencies and the line has a discount.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub discount_net_value_currency: Option<Decimal>,
    /// `discount_vat_value` in the reference currency. Required when the invoice has two
    /// currencies and the line has a discount.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub discount_vat_value_currency: Option<Decimal>,
    /// `discount_gross_value` in the reference currency. Required when the invoice has two
    /// currencies and the line has a discount.
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    pub discount_gross_value_currency: Option<Decimal>,
}

/// An invoice with any number of lines.
///
/// The invoice's totals are computed by adding up its lines. Start from
/// [`InvoiceRequestV2::new`] and set the optional fields you need:
///
/// ```
/// use keez_invoicing::{InvoicePartner, InvoiceRequestV2, PaymentType};
///
/// let invoice = InvoiceRequestV2 {
///     comments: Some("Thank you!".into()),
///     ..InvoiceRequestV2::new(
///         "INV",
///         20260101,
///         20260115,
///         "RON",
///         PaymentType::BankTransfer,
///         InvoicePartner::existing("KEEZ_PARTNER_ID"),
///         vec![/* lines */],
///     )
/// };
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct InvoiceRequestV2 {
    /// Invoice series, without spaces.
    pub series: String,
    /// Invoice number. Defaults to the next number of the series.
    ///
    /// Set it to make [`create`](crate::InvoiceClient::create) safe to repeat, because Keez
    /// rejects a number already used in the series. An update without it keeps the current
    /// number.
    pub number: Option<u64>,
    /// Invoice date, as `YYYYMMDD`.
    pub document_date: u32,
    /// Due date, as `YYYYMMDD`. Cannot precede `document_date`.
    pub due_date: u32,
    /// ISO 4217 code of the currency that the invoice is billed in, e.g. `RON`. The plain
    /// amounts (`net_amount`, ...) are in this currency.
    pub currency_code: String,
    /// Currency of the `*_currency` amounts: `EUR` for an invoice issued in RON but priced in
    /// EUR, or `RON` for a EUR invoice that also shows RON amounts.
    ///
    /// Leave it out when all amounts are in `currency_code`. Keez then drops the exchange rate
    /// and the `*_currency` amounts, so an invoice in a foreign currency that has either without
    /// it is rejected. A RON invoice is only rejected if it has both, with the amounts on a line:
    /// otherwise its `*_currency` amounts are left out without an error.
    pub reference_currency_code: Option<String>,
    /// Rate between `currency_code` and `reference_currency_code`, in RON per unit of the
    /// foreign currency. Required when the two differ, otherwise left out.
    pub exchange_rate: Option<Decimal>,
    /// How the invoice is paid.
    pub payment_type: PaymentType,
    /// The customer.
    pub partner: InvoicePartner,
    /// Invoice lines.
    pub items: Vec<InvoiceLineItem>,
    /// Whether VAT is due on collection (TVA la încasare).
    pub vat_on_collection: bool,
    /// Comments shown on the invoice.
    pub comments: Option<String>,
    /// The invoice that this one reverses.
    ///
    /// The quantities and amounts of a storno invoice are negative, but its unit prices stay
    /// positive. Set this again on every update: an update without it removes the reference,
    /// and a fetched invoice lacks it.
    pub storno: Option<InvoiceStorno>,
    /// Whether the place of supply is in Romania. An update without it clears it.
    pub supplier_location: Option<bool>,
    /// Marks a discount on the whole invoice.
    ///
    /// Keez then requires every line to carry the same discount settings, along with its own
    /// discount values.
    pub discount_type: Option<DiscountType>,
    /// Percentage of the invoice-wide discount. Required for [`DiscountType::Percent`].
    pub discount_percent: Option<Decimal>,
    /// Whether discounts apply to the net rather than the gross value. Defaults to the value
    /// that the discounted lines share.
    pub discount_value_on_net: Option<bool>,
    /// Total `original_net_amount` in the reference currency. Defaults to the total of the lines.
    pub original_net_amount_currency: Option<Decimal>,
    /// Total `original_vat_amount` in the reference currency. Defaults to the total of the lines.
    pub original_vat_amount_currency: Option<Decimal>,
    /// Total `net_amount` in the reference currency. Defaults to the total of the lines.
    pub net_amount_currency: Option<Decimal>,
    /// Total `vat_amount` in the reference currency. Defaults to the total of the lines.
    pub vat_amount_currency: Option<Decimal>,
    /// Total `gross_amount` in the reference currency. Defaults to the total of the lines.
    pub gross_amount_currency: Option<Decimal>,
    /// Total `excise_amount` in the reference currency. Defaults to the total of the lines.
    pub excise_amount_currency: Option<Decimal>,
    /// Total `discount_net_value` in the reference currency. Defaults to the total of the lines.
    pub discount_net_value_currency: Option<Decimal>,
    /// Total `discount_gross_value` in the reference currency. Defaults to the total of the lines.
    pub discount_gross_value_currency: Option<Decimal>,
    /// Total `discount_vat_value` in the reference currency. Defaults to the total of the lines.
    pub discount_vat_value_currency: Option<Decimal>,
}

impl InvoiceRequestV2 {
    /// An invoice without any of the optional fields.
    pub fn new(
        series: impl Into<String>,
        document_date: u32,
        due_date: u32,
        currency_code: impl Into<String>,
        payment_type: PaymentType,
        partner: impl Into<InvoicePartner>,
        items: Vec<InvoiceLineItem>,
    ) -> Self {
        Self {
            series: series.into(),
            number: None,
            document_date,
            due_date,
            currency_code: currency_code.into(),
            reference_currency_code: None,
            exchange_rate: None,
            payment_type,
            partner: partner.into(),
            items,
            vat_on_collection: false,
            comments: None,
            storno: None,
            supplier_location: None,
            discount_type: None,
            discount_percent: None,
            discount_value_on_net: None,
            original_net_amount_currency: None,
            original_vat_amount_currency: None,
            net_amount_currency: None,
            vat_amount_currency: None,
            gross_amount_currency: None,
            excise_amount_currency: None,
            discount_net_value_currency: None,
            discount_gross_value_currency: None,
            discount_vat_value_currency: None,
        }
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
