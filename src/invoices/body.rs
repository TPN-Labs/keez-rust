use rust_decimal::Decimal;
use serde::Serialize;

use super::request::{InvoiceLineItem, InvoiceRequestV2, Partner};
use crate::{PaymentType, number};

/// Invoice as Keez expects it: the header, its totals, and the lines.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InvoiceBody {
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
