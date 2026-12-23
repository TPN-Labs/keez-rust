use rust_decimal::{Decimal, RoundingStrategy};
use serde::Serialize;

use super::request::{
    DiscountType, InvoiceLineItem, InvoicePartner, InvoiceRequestV2, InvoiceStorno,
};
use crate::{PaymentType, number};

/// Invoice as Keez expects it: the header, its totals, and the lines.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InvoiceBody<'a> {
    series: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    number: Option<u64>,
    document_date: u32,
    due_date: u32,
    currency_code: &'a str,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    exchange_rate: Option<Decimal>,
    payment_type_id: PaymentType,
    vat_on_collection: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    comments: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    storno: Option<&'a InvoiceStorno>,
    #[serde(skip_serializing_if = "Option::is_none")]
    supplier_location: Option<bool>,
    partner: &'a InvoicePartner,
    #[serde(flatten)]
    totals: Totals,
    #[serde(skip_serializing_if = "Option::is_none")]
    discount_type: Option<DiscountType>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "number::option::serialize"
    )]
    discount_percent: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    discount_value_on_net: Option<bool>,
    invoice_details: Vec<InvoiceLineItem>,
}

macro_rules! amounts {
    (required: $($required:ident)*; optional: $($optional:ident)*;) => {
        /// Invoice totals, named like the line amounts they add up.
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Totals {
            $(#[serde(serialize_with = "number::serialize")]
            $required: Decimal,)*
            $(#[serde(skip_serializing_if = "Option::is_none", serialize_with = "number::option::serialize")]
            $optional: Option<Decimal>,)*
        }

        impl Totals {
            fn of(lines: &[InvoiceLineItem]) -> Self {
                Self {
                    $($required: lines.iter().map(|line| line.$required).sum(),)*
                    // Lines without the value count as zero.
                    $($optional: lines
                        .iter()
                        .filter_map(|line| line.$optional)
                        .reduce(|a, b| a + b),)*
                }
            }
        }

        /// The line as sent to Keez, which takes amounts with 2 decimals.
        fn line_body(line: &InvoiceLineItem) -> InvoiceLineItem {
            InvoiceLineItem {
                $($required: round_amount(line.$required),)*
                $($optional: line.$optional.map(round_amount),)*
                // Not sent, since the request cannot tell which currency they are in.
                unit_price_currency: None,
                original_net_amount_currency: None,
                original_vat_amount_currency: None,
                net_amount_currency: None,
                vat_amount_currency: None,
                gross_amount_currency: None,
                excise_amount_currency: None,
                discount_net_value_currency: None,
                discount_vat_value_currency: None,
                discount_gross_value_currency: None,
                ..line.clone()
            }
        }
    };
}

amounts! {
    required: original_net_amount original_vat_amount net_amount vat_amount gross_amount excise_amount;
    optional: discount_net_value discount_vat_value discount_gross_value;
}

/// Rounds to 2 decimals, half away from zero.
pub(super) fn round_amount(amount: Decimal) -> Decimal {
    amount.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// The discount basis shared by all discounted lines. A line that does not set it
/// differs from those that do.
fn shared_discount_basis(lines: &[InvoiceLineItem]) -> Option<bool> {
    let mut bases = lines
        .iter()
        .filter(|line| line.discount_type.is_some())
        .map(|line| line.discount_value_on_net);
    let first = bases.next()?;
    if bases.all(|basis| basis == first) {
        first
    } else {
        None
    }
}

impl<'a> From<&'a InvoiceRequestV2> for InvoiceBody<'a> {
    fn from(invoice: &'a InvoiceRequestV2) -> Self {
        // The totals add up the rounded amounts, to agree with the lines that Keez gets.
        let lines: Vec<_> = invoice.items.iter().map(line_body).collect();
        Self {
            series: &invoice.series,
            number: invoice.number,
            document_date: invoice.document_date,
            due_date: invoice.due_date,
            currency_code: &invoice.currency_code,
            exchange_rate: invoice.exchange_rate,
            payment_type_id: invoice.payment_type,
            vat_on_collection: invoice.vat_on_collection,
            comments: invoice.comments.as_deref(),
            storno: invoice.storno.as_ref(),
            supplier_location: invoice.supplier_location,
            partner: &invoice.partner,
            totals: Totals::of(&lines),
            discount_type: invoice.discount_type,
            discount_percent: invoice.discount_percent,
            discount_value_on_net: invoice
                .discount_value_on_net
                .or_else(|| shared_discount_basis(&lines)),
            invoice_details: lines,
        }
    }
}
