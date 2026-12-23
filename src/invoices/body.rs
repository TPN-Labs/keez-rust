use rust_decimal::{Decimal, RoundingStrategy};
use serde::Serialize;

use super::currency::{has_two_currencies, reference_currency};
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
    #[serde(skip_serializing_if = "Option::is_none")]
    reference_currency_code: Option<&'a str>,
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
    (
        required: $($required:ident)*;
        optional: $($optional:ident)*;
        currency: $($currency:ident)*;
    ) => {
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
        }

        impl Totals {
            /// `lines` are those of the body, which only have `*_currency` amounts if the
            /// invoice has two currencies.
            fn of(
                invoice: &InvoiceRequestV2,
                lines: &[InvoiceLineItem],
                has_two_currencies: bool,
            ) -> Self {
                // Lines without the value count as zero.
                let sum_if_any = |amount: fn(&InvoiceLineItem) -> Option<Decimal>| {
                    lines.iter().filter_map(amount).reduce(|a, b| a + b)
                };
                Self {
                    $($required: lines.iter().map(|line| line.$required).sum(),)*
                    $($optional: sum_if_any(|line| line.$optional),)*
                    $($currency: invoice
                        .$currency
                        .filter(|_| has_two_currencies)
                        .map(round_amount)
                        .or_else(|| sum_if_any(|line| line.$currency)),)*
                }
            }
        }

        /// The line as sent to Keez, which takes amounts with 2 decimals.
        ///
        /// The `*_currency` amounts are left out unless the invoice has two currencies.
        fn line_body(line: &InvoiceLineItem, has_two_currencies: bool) -> InvoiceLineItem {
            let line = InvoiceLineItem {
                unit_price_currency: line.unit_price_currency.filter(|_| has_two_currencies),
                // Like the plain one, this is sent even without excise.
                excise_amount_currency: has_two_currencies
                    .then(|| line.excise_amount_currency.unwrap_or_default()),
                ..line.clone()
            };
            InvoiceLineItem {
                $($required: round_amount(line.$required),)*
                $($optional: line.$optional.map(round_amount),)*
                $($currency: line.$currency.filter(|_| has_two_currencies).map(round_amount),)*
                ..line
            }
        }
    };
}

amounts! {
    required: original_net_amount original_vat_amount net_amount vat_amount gross_amount excise_amount;
    optional: discount_net_value discount_vat_value discount_gross_value;
    currency: original_net_amount_currency original_vat_amount_currency net_amount_currency
        vat_amount_currency gross_amount_currency excise_amount_currency
        discount_net_value_currency discount_vat_value_currency discount_gross_value_currency;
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
        let has_two_currencies = has_two_currencies(invoice);
        // The totals add up the rounded amounts, to agree with the lines that Keez gets.
        let lines: Vec<_> = invoice
            .items
            .iter()
            .map(|line| line_body(line, has_two_currencies))
            .collect();
        Self {
            series: &invoice.series,
            number: invoice.number,
            document_date: invoice.document_date,
            due_date: invoice.due_date,
            currency_code: &invoice.currency_code,
            reference_currency_code: reference_currency(invoice),
            exchange_rate: invoice.exchange_rate,
            payment_type_id: invoice.payment_type,
            vat_on_collection: invoice.vat_on_collection,
            comments: invoice.comments.as_deref(),
            storno: invoice.storno.as_ref(),
            supplier_location: invoice.supplier_location,
            partner: &invoice.partner,
            totals: Totals::of(invoice, &lines, has_two_currencies),
            discount_type: invoice.discount_type,
            discount_percent: invoice.discount_percent,
            discount_value_on_net: invoice
                .discount_value_on_net
                .or_else(|| shared_discount_basis(&lines)),
            invoice_details: lines,
        }
    }
}
