mod common;

use common::*;
use keez_invoicing::{
    DiscountType, Error, InvoiceLineItem, InvoicePartner, InvoiceRequestV2, InvoiceStorno, Partner,
};
use rust_decimal::dec;
use serde_json::json;

fn natural_person() -> Partner {
    Partner {
        is_legal_person: false,
        partner_name: "Ion Mihailescu".into(),
        ..Default::default()
    }
}

/// 60% off.
fn discounted() -> InvoiceLineItem {
    InvoiceLineItem {
        discount_type: Some(DiscountType::Percent),
        discount_percent: Some(dec!(60)),
        discount_net_value: Some(dec!(60)),
        discount_vat_value: Some(dec!(12.6)),
        discount_gross_value: Some(dec!(72.6)),
        net_amount: dec!(40),
        vat_amount: dec!(8.4),
        gross_amount: dec!(48.4),
        ..line()
    }
}

fn valid() -> InvoiceRequestV2 {
    invoice(vec![line()])
}

fn percent_off(percent: Option<rust_decimal::Decimal>) -> InvoiceRequestV2 {
    InvoiceRequestV2 {
        discount_type: Some(DiscountType::Percent),
        discount_percent: percent,
        ..valid()
    }
}

/// Asserts that `create` and `update` report exactly `expected`, without sending anything.
async fn assert_problems(request: &InvoiceRequestV2, expected: &[&str]) {
    let (server, client) = setup().await;
    let invoices = client.invoices();
    for error in [
        invoices.create(request).await.unwrap_err(),
        invoices.update("inv", request).await.unwrap_err(),
    ] {
        assert!(matches!(error, Error::Validation { .. }), "{error:?}");
        assert_eq!(error.problems(), expected);
        assert_eq!(
            error.to_string(),
            format!("Invalid invoice: {}", expected.join("; "))
        );
    }
    // Not even for a token.
    assert!(server.received_requests().await.unwrap().is_empty());
}

async fn assert_accepted(request: &InvoiceRequestV2) {
    let (server, client) = setup().await;
    let route = "/client-eid/invoices";
    mock(&server, "POST", route, 201, json!({"externalId": "inv"})).await;
    mock(&server, "PUT", &format!("{route}/inv"), 200, json!({})).await;
    client.invoices().create(request).await.unwrap();
    client.invoices().update("inv", request).await.unwrap();
}

#[tokio::test]
async fn series_and_currency_are_required() {
    for blank in ["", " \t"] {
        let request = InvoiceRequestV2 {
            series: blank.into(),
            ..valid()
        };
        assert_problems(&request, &["series is required"]).await;
        let request = InvoiceRequestV2 {
            currency_code: blank.into(),
            ..valid()
        };
        assert_problems(&request, &["currency_code is required"]).await;
    }
}

#[tokio::test]
async fn a_series_cannot_contain_spaces() {
    for series in ["INV 1", "INV\t1", " INV", "INV\u{a0}1"] {
        let request = InvoiceRequestV2 {
            series: series.into(),
            ..valid()
        };
        assert_problems(&request, &["series cannot contain spaces"]).await;
    }
}

#[tokio::test]
async fn dates_must_be_real_days() {
    for date in [
        0, 2026011, 20260230, 20250229, 20261301, 20260100, 9991231, 100000101, 120260101,
    ] {
        let problem = |field| format!("{field} must be a real day as YYYYMMDD, got {date}");
        let request = InvoiceRequestV2 {
            document_date: date,
            ..valid()
        };
        assert_problems(&request, &[&problem("document_date")]).await;
        let request = InvoiceRequestV2 {
            due_date: date,
            ..valid()
        };
        assert_problems(&request, &[&problem("due_date")]).await;
    }
}

#[tokio::test]
async fn accepts_the_first_and_last_day_and_leap_days() {
    for date in [10000101, 20240229, 99991231] {
        let request = InvoiceRequestV2 {
            document_date: date,
            due_date: date,
            ..valid()
        };
        assert_accepted(&request).await;
    }
}

#[tokio::test]
async fn the_due_date_cannot_be_before_the_document_date() {
    let request = InvoiceRequestV2 {
        document_date: 20260102,
        due_date: 20260101,
        ..valid()
    };
    let problem = "due_date (20260101) cannot be before document_date (20260102)";
    assert_problems(&request, &[problem]).await;
}

#[tokio::test]
async fn a_storno_needs_the_series_and_date_of_the_reversed_invoice() {
    let with_storno = |series: &str, date| InvoiceRequestV2 {
        storno: Some(InvoiceStorno {
            series: series.into(),
            number: 10,
            date,
        }),
        ..valid()
    };
    assert_problems(&with_storno(" ", 20240215), &["storno.series is required"]).await;
    for date in [0, 202402, 20240230] {
        let problem = format!("storno.date must be a real day as YYYYMMDD, got {date}");
        assert_problems(&with_storno("SERIE", date), &[&problem]).await;
    }
    assert_accepted(&with_storno("SERIE", 20240215)).await;
}

#[tokio::test]
async fn a_partner_reference_needs_an_id() {
    for blank in ["", "  "] {
        let request = InvoiceRequestV2 {
            partner: InvoicePartner::existing(blank),
            ..valid()
        };
        assert_problems(&request, &["partner.external_id is required"]).await;
    }
}

#[tokio::test]
async fn a_natural_person_needs_an_address() {
    let with_cnp = Partner {
        address_details: Some(" ".into()),
        identification_number: Some("1920312418251".into()),
        ..natural_person()
    };
    let with_blank_id = Partner {
        external_id: Some(" ".into()),
        ..natural_person()
    };
    for partner in [natural_person(), with_cnp, with_blank_id] {
        let request = InvoiceRequestV2 {
            partner: partner.into(),
            ..valid()
        };
        let problem = "partner.address_details is required for a natural person";
        assert_problems(&request, &[problem]).await;
    }
}

#[tokio::test]
async fn accepts_a_natural_person_with_an_address_or_an_id() {
    let with_address = Partner {
        address_details: Some("Str. Comerciala nr. 4".into()),
        ..natural_person()
    };
    let existing = Partner {
        external_id: Some("partner-1".into()),
        ..natural_person()
    };
    for partner in [with_address, existing] {
        let request = InvoiceRequestV2 {
            partner: partner.into(),
            ..valid()
        };
        assert_accepted(&request).await;
    }
}

#[tokio::test]
async fn an_invoice_needs_lines_with_an_item() {
    assert_problems(&invoice(vec![]), &["items must contain at least one line"]).await;

    let without_item = InvoiceLineItem {
        item_external_id: " ".into(),
        ..line()
    };
    assert_problems(
        &invoice(vec![without_item.clone()]),
        &["items[0].item_external_id is required"],
    )
    .await;
    assert_problems(
        &invoice(vec![line(), without_item]),
        &["items[1].item_external_id is required"],
    )
    .await;
}

#[tokio::test]
async fn a_percent_discount_needs_a_percentage_below_100() {
    for (percent, problem) in [
        (
            None,
            "discount_percent is required when discount_type is Percent",
        ),
        (Some(dec!(100)), "discount_percent must be below 100"),
        (Some(dec!(100.5)), "discount_percent must be below 100"),
    ] {
        let discounted = InvoiceLineItem {
            discount_percent: percent,
            ..discounted()
        };
        let on_line = format!("items[0].{problem}");
        assert_problems(&invoice(vec![discounted.clone()]), &[&on_line]).await;

        let request = InvoiceRequestV2 {
            items: vec![discounted],
            ..percent_off(percent)
        };
        assert_problems(&request, &[problem, &on_line]).await;
    }
}

#[tokio::test]
async fn a_discount_must_be_below_the_net_amount() {
    for (original_net_amount, discount_net_value) in [
        (dec!(100), dec!(100)),
        // Equal once rounded.
        (dec!(100), dec!(99.995)),
        (dec!(-100), dec!(-100.01)),
        (dec!(0), dec!(0.01)),
    ] {
        let line = InvoiceLineItem {
            original_net_amount,
            discount_net_value: Some(discount_net_value),
            ..discounted()
        };
        let problem = "items[0].discount_net_value must be below the net amount before discount \
                       (original_net_amount)";
        assert_problems(&invoice(vec![line]), &[problem]).await;
    }
}

#[tokio::test]
async fn accepts_discounts_that_leave_something() {
    let changed = |original_net_amount, discount_net_value| InvoiceLineItem {
        original_net_amount,
        discount_net_value: Some(discount_net_value),
        ..discounted()
    };
    for line in [
        // More than what is left of the line.
        discounted(),
        changed(dec!(-100), dec!(-60)),
        changed(dec!(0), dec!(0)),
        changed(dec!(0), dec!(0.004)),
        InvoiceLineItem {
            discount_percent: Some(dec!(99.99)),
            ..changed(dec!(100), dec!(99.99))
        },
        // Keez ignores the percentage of a value discount.
        InvoiceLineItem {
            discount_type: Some(DiscountType::Value),
            discount_percent: Some(dec!(100)),
            ..discounted()
        },
    ] {
        assert_accepted(&invoice(vec![line])).await;
    }
}

#[tokio::test]
async fn lines_must_share_an_invoice_wide_discount() {
    let problem = "must have the same discount_type and discount_percent as the invoice";
    let value = InvoiceLineItem {
        discount_type: Some(DiscountType::Value),
        ..discounted()
    };
    let request = InvoiceRequestV2 {
        items: vec![discounted(), line(), value.clone()],
        ..percent_off(Some(dec!(60)))
    };
    assert_problems(
        &request,
        &[
            &format!("items[1] {problem}"),
            &format!("items[2] {problem}"),
        ],
    )
    .await;

    let request = InvoiceRequestV2 {
        items: vec![discounted()],
        ..percent_off(Some(dec!(50)))
    };
    assert_problems(&request, &[&format!("items[0] {problem}")]).await;

    // The scale of the percentage does not matter, and value discounts have none.
    let request = InvoiceRequestV2 {
        items: vec![discounted()],
        ..percent_off(Some(dec!(60.00)))
    };
    assert_accepted(&request).await;
    let request = InvoiceRequestV2 {
        discount_type: Some(DiscountType::Value),
        items: vec![value],
        ..valid()
    };
    assert_accepted(&request).await;
}

/// The percentage of the line is missing, but does not differ from the invoice's 0.
#[tokio::test]
async fn a_missing_percentage_counts_as_zero_when_compared() {
    let request = InvoiceRequestV2 {
        items: vec![InvoiceLineItem {
            discount_percent: None,
            ..discounted()
        }],
        ..percent_off(Some(dec!(0)))
    };
    let problem = "items[0].discount_percent is required when discount_type is Percent";
    assert_problems(&request, &[problem]).await;
}

#[tokio::test]
async fn every_problem_is_reported_at_once() {
    let request = InvoiceRequestV2 {
        series: "A B".into(),
        due_date: 20260101,
        ..invoice(vec![InvoiceLineItem {
            item_external_id: String::new(),
            ..line()
        }])
    };
    let expected = [
        "series cannot contain spaces",
        "due_date (20260101) cannot be before document_date (20260328)",
        "items[0].item_external_id is required",
    ];
    assert_problems(&request, &expected).await;
}
