//! Which amounts of an invoice are in which currency.
//!
//! Keez bills the plain amounts in `currency_code`, whatever else is sent. The `*_currency`
//! amounts are the same amounts in `reference_currency_code`. Without one, Keez sets the rate to
//! 1 and drops them: 482 RON sent next to 100 EUR on an invoice in EUR was issued as 482 EUR.

use rust_decimal::Decimal;

use super::request::{InvoiceLineItem, InvoiceRequestV2};
use crate::validate::Problems;

const LOCAL_CURRENCY: &str = "RON";

const CURRENCY_SETUPS: &str = "Plain amounts (net_amount, ...) are in currency_code and \
     *_currency amounts in reference_currency_code. If all amounts are in one currency, leave \
     out reference_currency_code, exchange_rate and the *_currency amounts";

/// The currencies of an invoice.
enum Currencies {
    /// Only RON.
    Local,
    /// One other currency. The reference currency is missing, or the same.
    Foreign,
    /// The `*_currency` amounts are in another currency than the plain ones.
    Two,
}

impl Currencies {
    fn of(invoice: &InvoiceRequestV2) -> Self {
        let currency = invoice.currency_code.trim();
        let reference = reference_currency(invoice);
        if !is_foreign(currency) && !reference.is_some_and(is_foreign) {
            Self::Local
        } else if reference.is_none_or(|reference| reference.eq_ignore_ascii_case(currency)) {
            Self::Foreign
        } else {
            Self::Two
        }
    }
}

fn is_foreign(currency_code: &str) -> bool {
    !currency_code.is_empty() && !currency_code.eq_ignore_ascii_case(LOCAL_CURRENCY)
}

/// The reference currency, unless it is blank. Without the spaces around it, which would make
/// the invoice's own currency look like a second one.
pub(super) fn reference_currency(invoice: &InvoiceRequestV2) -> Option<&str> {
    invoice
        .reference_currency_code
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
}

/// Whether the `*_currency` amounts belong in the body.
pub(super) fn has_two_currencies(invoice: &InvoiceRequestV2) -> bool {
    matches!(Currencies::of(invoice), Currencies::Two)
}

/// Rejects amounts that Keez would drop or bill in the wrong currency.
pub(super) fn check_currencies(problems: &mut Problems, invoice: &InvoiceRequestV2) {
    match Currencies::of(invoice) {
        Currencies::Local => reject_unnamed_currency(problems, invoice),
        Currencies::Foreign => reject_second_set_without_currency(problems, invoice),
        Currencies::Two => check_second_set(problems, invoice),
    }
}

/// Whether there is a rate that says something: a rate of 1 says the same as none.
///
/// Any other one counts, also 0, which is what a failed rate lookup returns.
fn has_rate(invoice: &InvoiceRequestV2) -> bool {
    invoice
        .exchange_rate
        .is_some_and(|rate| rate != Decimal::ONE)
}

/// A rate next to currency amounts means a foreign price, which would be lost without the name
/// of its currency.
fn reject_unnamed_currency(problems: &mut Problems, invoice: &InvoiceRequestV2) {
    let has_foreign_price = invoice
        .items
        .iter()
        .flat_map(required_amounts)
        .any(|(_, amount)| amount.is_some());
    if has_rate(invoice) && has_foreign_price {
        problems.push(
            "reference_currency_code is required when a RON invoice has an exchange_rate and \
             *_currency amounts. Set it to the currency of those amounts, e.g. 'EUR'",
        );
    }
}

/// Without a second currency, an invoice cannot carry a rate or a second set of amounts.
/// Amounts of 0 are ignored: they say nothing.
fn reject_second_set_without_currency(problems: &mut Problems, invoice: &InvoiceRequestV2) {
    let has_amounts = header_amounts(invoice)
        .into_iter()
        .chain(invoice.items.iter().flat_map(line_amounts))
        .any(is_not_zero);
    if !has_rate(invoice) && !has_amounts {
        return;
    }
    let code = &invoice.currency_code;
    let problem = if reference_currency(invoice).is_some() {
        format!(
            "reference_currency_code must differ from currency_code when an invoice in {code} \
             has an exchange_rate other than 1 or *_currency amounts: Keez bills the plain \
             amounts (net_amount, ...) in {code}."
        )
    } else {
        format!(
            "reference_currency_code is required when an invoice in {code} has an exchange_rate \
             or *_currency amounts: without it Keez drops them and bills the plain amounts \
             (net_amount, ...) in {code}."
        )
    };
    problems.push(format!(
        "{problem} For amounts in {code} only, leave out exchange_rate and the *_currency \
         amounts. For two sets of amounts, set reference_currency_code to the other currency: \
         the plain amounts are in currency_code and the *_currency amounts in \
         reference_currency_code"
    ));
}

/// Requires a rate and the amounts of every line in the reference currency.
fn check_second_set(problems: &mut Problems, invoice: &InvoiceRequestV2) {
    let mut missing = MissingFields {
        problems,
        is_explained: false,
    };
    // The amounts are only needed with a usable rate, so they are not looked at without one.
    match invoice.exchange_rate {
        None => missing.push("exchange_rate"),
        Some(rate) if rate <= Decimal::ZERO => {
            missing
                .problems
                .push("exchange_rate must be greater than 0");
        }
        Some(_) => {
            for (index, line) in invoice.items.iter().enumerate() {
                check_line_amounts(&mut missing, &format!("items[{index}]"), line);
            }
        }
    }
}

/// `path` leads to the line, e.g. `items[0]`.
fn check_line_amounts(missing: &mut MissingFields, path: &str, line: &InvoiceLineItem) {
    for (field, amount) in required_amounts(line) {
        if amount.is_none() {
            missing.push(&format!("{path}.{field}"));
        }
    }
    if !line.excise_amount.is_zero() && line.excise_amount_currency.is_none() {
        missing.push(&format!("{path}.excise_amount_currency"));
    }
    for (field, plain, currency) in [
        (
            "discount_net_value",
            line.discount_net_value,
            line.discount_net_value_currency,
        ),
        (
            "discount_gross_value",
            line.discount_gross_value,
            line.discount_gross_value_currency,
        ),
        (
            "discount_vat_value",
            line.discount_vat_value,
            line.discount_vat_value_currency,
        ),
    ] {
        if is_not_zero(currency) && plain.is_none() {
            missing.push(&format!("{path}.{field}"));
        }
        if (line.discount_type.is_some() || is_not_zero(plain)) && currency.is_none() {
            missing.push(&format!("{path}.{field}_currency"));
        }
    }
}

/// Reports missing fields. The explanation is long, so only the first one carries it.
struct MissingFields<'a> {
    problems: &'a mut Problems,
    is_explained: bool,
}

impl MissingFields<'_> {
    fn push(&mut self, field: &str) {
        let problem =
            format!("{field} is required when the invoice involves a currency other than RON");
        self.problems.push(if self.is_explained {
            problem
        } else {
            format!("{problem}. {CURRENCY_SETUPS}")
        });
        self.is_explained = true;
    }
}

fn is_not_zero(amount: Option<Decimal>) -> bool {
    amount.is_some_and(|amount| !amount.is_zero())
}

/// The fields that every line of an invoice with two currencies needs.
fn required_amounts(line: &InvoiceLineItem) -> [(&'static str, Option<Decimal>); 6] {
    [
        ("unit_price_currency", line.unit_price_currency),
        (
            "original_net_amount_currency",
            line.original_net_amount_currency,
        ),
        (
            "original_vat_amount_currency",
            line.original_vat_amount_currency,
        ),
        ("net_amount_currency", line.net_amount_currency),
        ("vat_amount_currency", line.vat_amount_currency),
        ("gross_amount_currency", line.gross_amount_currency),
    ]
}

/// Every field of a line that only means something next to a reference currency.
fn line_amounts(line: &InvoiceLineItem) -> [Option<Decimal>; 10] {
    [
        line.unit_price_currency,
        line.original_net_amount_currency,
        line.original_vat_amount_currency,
        line.net_amount_currency,
        line.vat_amount_currency,
        line.gross_amount_currency,
        line.excise_amount_currency,
        line.discount_net_value_currency,
        line.discount_gross_value_currency,
        line.discount_vat_value_currency,
    ]
}

/// Like [`line_amounts`], for the header.
fn header_amounts(invoice: &InvoiceRequestV2) -> [Option<Decimal>; 9] {
    [
        invoice.original_net_amount_currency,
        invoice.original_vat_amount_currency,
        invoice.net_amount_currency,
        invoice.vat_amount_currency,
        invoice.gross_amount_currency,
        invoice.excise_amount_currency,
        invoice.discount_net_value_currency,
        invoice.discount_gross_value_currency,
        invoice.discount_vat_value_currency,
    ]
}
