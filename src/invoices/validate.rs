//! Rules that Keez documents under "Validări" for
//! [creating an invoice](https://app.keez.ro/help/api/invoice_create.html).

use chrono::NaiveDate;
use rust_decimal::Decimal;

use super::body::round_amount;
use super::currency::check_currencies;
use super::request::{
    DiscountType, InvoiceLineItem, InvoicePartner, InvoiceRequestV2, InvoiceStorno,
};
use crate::Error;
use crate::validate::Problems;

/// Reports everything wrong with an invoice at once.
pub(super) fn validate_invoice(invoice: &InvoiceRequestV2) -> Result<(), Error> {
    let mut problems = Problems::default();
    check_header(&mut problems, invoice);
    check_dates(&mut problems, invoice.document_date, invoice.due_date);
    if let Some(storno) = &invoice.storno {
        check_storno(&mut problems, storno);
    }
    check_partner(&mut problems, &invoice.partner);
    check_discount_percent(
        &mut problems,
        "",
        invoice.discount_type,
        invoice.discount_percent,
    );
    if invoice.items.is_empty() {
        problems.push("items must contain at least one line");
    } else {
        for (index, line) in invoice.items.iter().enumerate() {
            check_line(&mut problems, &format!("items[{index}]"), line, invoice);
        }
        check_currencies(&mut problems, invoice);
    }
    problems.into_result("invoice")
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

fn check_header(problems: &mut Problems, invoice: &InvoiceRequestV2) {
    if is_blank(&invoice.series) {
        problems.push("series is required");
    } else if invoice.series.contains(char::is_whitespace) {
        problems.push("series cannot contain spaces");
    }
    if is_blank(&invoice.currency_code) {
        problems.push("currency_code is required");
    }
}

fn check_dates(problems: &mut Problems, document_date: u32, due_date: u32) {
    let mut all_real = true;
    for (field, date) in [("document_date", document_date), ("due_date", due_date)] {
        all_real &= check_day(problems, field, date);
    }
    if all_real && due_date < document_date {
        problems.push(format!(
            "due_date ({due_date}) cannot be before document_date ({document_date})"
        ));
    }
}

/// Returns whether `date` is a real day.
fn check_day(problems: &mut Problems, field: &str, date: u32) -> bool {
    let is_real = is_real_day(date);
    if !is_real {
        problems.push(format!(
            "{field} must be a real day as YYYYMMDD, got {date}"
        ));
    }
    is_real
}

fn is_real_day(date: u32) -> bool {
    let (year, month, day) = (date / 10_000, date / 100 % 100, date % 100);
    (1000..=9999).contains(&year) && NaiveDate::from_ymd_opt(year as i32, month, day).is_some()
}

/// Keez cannot check the reference itself if the reversed invoice was issued outside Keez.
fn check_storno(problems: &mut Problems, storno: &InvoiceStorno) {
    if is_blank(&storno.series) {
        problems.push("storno.series is required");
    }
    check_day(problems, "storno.date", storno.date);
}

fn check_partner(problems: &mut Problems, partner: &InvoicePartner) {
    match partner {
        InvoicePartner::Reference(reference) => {
            if is_blank(&reference.external_id) {
                problems.push("partner.external_id is required");
            }
        }
        InvoicePartner::Details(partner) => {
            let is_missing = |field: &Option<String>| field.as_deref().is_none_or(is_blank);
            // Keez documents a CNP as an alternative to the address, but rejects a natural
            // person without an address.
            if !partner.is_legal_person
                && is_missing(&partner.external_id)
                && is_missing(&partner.address_details)
            {
                problems.push("partner.address_details is required for a natural person");
            }
        }
    }
}

/// `path` leads to the discount, e.g. `items[0].`.
fn check_discount_percent(
    problems: &mut Problems,
    path: &str,
    discount_type: Option<DiscountType>,
    discount_percent: Option<Decimal>,
) {
    // Keez ignores the percentage of any other discount type.
    if discount_type != Some(DiscountType::Percent) {
        return;
    }
    match discount_percent {
        None => problems.push(format!(
            "{path}discount_percent is required when discount_type is Percent"
        )),
        // Keez documents 100 as the limit, but also rejects a discount of the whole line.
        Some(percent) if percent >= Decimal::ONE_HUNDRED => {
            problems.push(format!("{path}discount_percent must be below 100"));
        }
        Some(_) => {}
    }
}

/// `path` leads to the line, e.g. `items[0]`.
fn check_line(
    problems: &mut Problems,
    path: &str,
    line: &InvoiceLineItem,
    invoice: &InvoiceRequestV2,
) {
    if is_blank(&line.item_external_id) {
        problems.push(format!("{path}.item_external_id is required"));
    }
    check_discount_percent(
        problems,
        &format!("{path}."),
        line.discount_type,
        line.discount_percent,
    );
    // Absolute values, because storno lines are negative.
    let discount = round_amount(line.discount_net_value.unwrap_or_default()).abs();
    if !discount.is_zero() && discount >= round_amount(line.original_net_amount).abs() {
        problems.push(format!(
            "{path}.discount_net_value must be below the net amount before discount \
             (original_net_amount)"
        ));
    }
    if invoice.discount_type.is_some() && !has_same_discount(line, invoice) {
        problems.push(format!(
            "{path} must have the same discount_type and discount_percent as the invoice"
        ));
    }
}

fn has_same_discount(line: &InvoiceLineItem, invoice: &InvoiceRequestV2) -> bool {
    line.discount_type == invoice.discount_type
        && (invoice.discount_type != Some(DiscountType::Percent)
            || line.discount_percent.unwrap_or_default()
                == invoice.discount_percent.unwrap_or_default())
}
