mod common;

use common::*;
use keez_invoicing::{
    AllInvoicesResponse, DiscountType, InvoiceResponse, InvoiceStorno, MeasureUnit, PaymentType,
};
use rust_decimal::dec;
use serde_json::{Value, json};

const INVOICES: &str = "/client-eid/invoices";

/// Reads `body` as the answer for a single invoice.
async fn get(body: Value) -> InvoiceResponse {
    let (server, client) = setup().await;
    mock(&server, "GET", &format!("{INVOICES}/inv"), 200, body).await;
    client.invoices().get_by_id("inv").await.unwrap()
}

/// Reads `body` as the answer for a list of invoices.
async fn get_all(body: Value) -> AllInvoicesResponse {
    let (server, client) = setup().await;
    mock(&server, "GET", INVOICES, 200, body).await;
    client.invoices().get_all(None).await.unwrap()
}

fn parse(fixture: &str) -> Value {
    serde_json::from_str(fixture).unwrap()
}

#[tokio::test]
async fn reads_an_invoice() {
    let (server, client) = setup().await;
    let body = json!({
        "series": "PDI",
        "number": 1,
        "status": "Draft",
        "documentDate": 20230423,
        "dueDate": 20230430,
        "currencyCode": "RON",
        "paymentTypeId": 3,
        "netAmount": 100.1,
        "vatAmount": 19,
        "grossAmount": 119.1,
        "partner": {"isLegalPerson": false, "partnerName": "Ion", "identificationNumber": null},
        "invoiceDetails": [{
            "itemExternalId": "item",
            "measureUnitId": 5,
            "quantity": 1,
            "unitPrice": 100.1,
            "netAmount": 100.1,
            "vatAmount": 19,
            "grossAmount": 119.1,
        }],
    });
    mock(&server, "GET", &format!("{INVOICES}/inv"), 200, body).await;

    let invoice = client.invoices().get_by_id("inv").await.unwrap();
    assert_eq!(invoice.gross_amount, dec!(119.1));
    assert_eq!(invoice.payment_type_id, Some(PaymentType::BankTransfer));
    assert_eq!(invoice.partner.identification_number, None);
    assert_eq!(invoice.items[0].measure_unit_id, Some(MeasureUnit::Hour));
    assert_eq!(invoice.supplier_location, None);
    assert_eq!(invoice.discount_type, None);
    assert_eq!(invoice.discount_percent, None);
}

/// An update without them clears them, so callers must be able to read them first.
#[tokio::test]
async fn reads_the_place_of_supply_and_the_invoice_wide_discount() {
    let (server, client) = setup().await;
    let body = json!({
        "series": "PDI",
        "documentDate": 20230423,
        "currencyCode": "RON",
        "netAmount": 90,
        "vatAmount": 18.9,
        "grossAmount": 108.9,
        "supplierLocation": false,
        "discountType": "Percent",
        "discountPercent": 10,
        "partner": {"isLegalPerson": true, "partnerName": "DIGITAL KEEZ SRL"},
        "invoiceDetails": [],
    });
    mock(&server, "GET", &format!("{INVOICES}/inv"), 200, body).await;

    let invoice = client.invoices().get_by_id("inv").await.unwrap();
    assert_eq!(invoice.supplier_location, Some(false));
    assert_eq!(invoice.discount_type, Some(DiscountType::Percent));
    assert_eq!(invoice.discount_percent, Some(dec!(10)));
}

#[tokio::test]
async fn reads_every_invoice_fixture() {
    for (fixture, gross_amount) in [
        (include_str!("fixtures/invoice-ron.json"), dec!(1210)),
        (include_str!("fixtures/invoice-eur-only.json"), dec!(1000)),
        (
            include_str!("fixtures/invoice-ron-eur-storno.json"),
            dec!(-6050),
        ),
        (include_str!("fixtures/staging/invoice-ron.json"), dec!(121)),
        (
            include_str!("fixtures/staging/invoice-eur.json"),
            dec!(602.18),
        ),
        (
            include_str!("fixtures/staging/invoice-discount.json"),
            dec!(76.23),
        ),
    ] {
        let invoice = get(parse(fixture)).await;
        assert_eq!(invoice.gross_amount, gross_amount);
        assert!(invoice.remaining_amount.is_some());
        assert_eq!(invoice.excise_amount_local, Some(dec!(0)));
        // Not returned, not even for storno invoices.
        assert_eq!(invoice.storno, None);
    }
}

#[tokio::test]
async fn reads_the_amounts_in_both_currencies() {
    let invoice = get(parse(include_str!("fixtures/staging/invoice-eur.json"))).await;
    assert_eq!(invoice.currency_code, "RON");
    assert_eq!(invoice.reference_currency_code.as_deref(), Some("EUR"));
    assert_eq!(invoice.exchange_rate, Some(dec!(4.9767)));
    assert_eq!(invoice.net_amount, dec!(497.67));
    assert_eq!(invoice.net_amount_currency, Some(dec!(100)));
    assert_eq!(invoice.remaining_amount, Some(dec!(602.18)));
    assert_eq!(invoice.excise_amount_local, Some(dec!(0)));
    assert_eq!(invoice.items[0].unit_price, dec!(248.835));
    assert_eq!(invoice.items[0].unit_price_currency, Some(dec!(50)));

    let storno = get(parse(include_str!("fixtures/invoice-ron-eur-storno.json"))).await;
    assert_eq!(storno.gross_amount, dec!(-6050));
    assert_eq!(storno.gross_amount_currency, Some(dec!(-1210)));
    assert_eq!(storno.items[0].gross_amount, dec!(-6050));
    assert_eq!(storno.items[0].gross_amount_currency, Some(dec!(-1210)));
}

#[tokio::test]
async fn reads_every_currency_amount() {
    let amounts = json!({
        "originalNetAmountCurrency": 1,
        "originalVatAmountCurrency": 2,
        "netAmountCurrency": 3,
        "vatAmountCurrency": 4,
        "grossAmountCurrency": 5,
        "exciseAmountCurrency": 6,
        "discountNetValueCurrency": 7,
        "discountGrossValueCurrency": 8,
        "discountVatValueCurrency": 9,
    });
    let mut body = parse(include_str!("fixtures/invoice-ron.json"));
    for (key, amount) in amounts.as_object().unwrap() {
        body[key] = amount.clone();
        body["invoiceDetails"][0][key] = amount.clone();
    }

    let invoice = get(body).await;
    macro_rules! assert_amounts {
        ($object:expr) => {
            assert_eq!($object.original_net_amount_currency, Some(dec!(1)));
            assert_eq!($object.original_vat_amount_currency, Some(dec!(2)));
            assert_eq!($object.net_amount_currency, Some(dec!(3)));
            assert_eq!($object.vat_amount_currency, Some(dec!(4)));
            assert_eq!($object.gross_amount_currency, Some(dec!(5)));
            assert_eq!($object.excise_amount_currency, Some(dec!(6)));
            assert_eq!($object.discount_net_value_currency, Some(dec!(7)));
            assert_eq!($object.discount_gross_value_currency, Some(dec!(8)));
            assert_eq!($object.discount_vat_value_currency, Some(dec!(9)));
        };
    }
    assert_amounts!(invoice);
    assert_amounts!(invoice.items[0]);
}

#[tokio::test]
async fn reads_the_discount_on_the_invoice_and_its_lines() {
    let invoice = get(parse(include_str!(
        "fixtures/staging/invoice-discount.json"
    )))
    .await;
    assert_eq!(invoice.discount_type, Some(DiscountType::Percent));
    assert_eq!(invoice.discount_percent, Some(dec!(10)));
    assert_eq!(invoice.discount_value_on_net, Some(true));
    assert_eq!(invoice.discount_net_value, Some(dec!(7)));
    assert_eq!(invoice.discount_vat_value, Some(dec!(1.47)));
    assert_eq!(invoice.discount_gross_value, Some(dec!(8.47)));

    assert_eq!(invoice.items.len(), 2);
    for (line, net, vat, gross) in [
        (&invoice.items[0], dec!(3), dec!(0.63), dec!(3.63)),
        (&invoice.items[1], dec!(4), dec!(0.84), dec!(4.84)),
    ] {
        assert_eq!(line.discount_type, Some(DiscountType::Percent));
        assert_eq!(line.discount_percent, Some(dec!(10)));
        assert_eq!(line.discount_value_on_net, Some(true));
        assert_eq!(line.discount_net_value, Some(net));
        assert_eq!(line.discount_vat_value, Some(vat));
        assert_eq!(line.discount_gross_value, Some(gross));
    }
}

/// Staging does not return it, but the Keez docs name it.
#[tokio::test]
async fn reads_the_reversed_invoice() {
    let mut body = parse(include_str!("fixtures/invoice-ron-eur-storno.json"));
    body["storno"] = json!({"series": "TST", "number": 1, "date": 20260101});
    assert_eq!(
        get(body.clone()).await.storno,
        Some(InvoiceStorno {
            series: "TST".into(),
            number: 1,
            date: 20260101,
        })
    );

    body["storno"] = Value::Null;
    assert_eq!(get(body).await.storno, None);
}

/// The Keez docs show `false` as an example, and references by year instead of date before
/// June 2025.
#[tokio::test]
async fn reads_an_invoice_despite_an_unusable_storno_reference() {
    let mut body = parse(include_str!("fixtures/invoice-ron-eur-storno.json"));
    for storno in [
        json!(false),
        json!({}),
        json!({"series": "TST", "number": 1, "year": 2025}),
        json!({"series": "TST", "number": 1, "date": null}),
    ] {
        body["storno"] = storno;
        let invoice = get(body.clone()).await;
        assert_eq!(invoice.storno, None);
        assert_eq!(invoice.gross_amount, dec!(-6050));
    }
}

#[tokio::test]
async fn reads_the_invoice_list() {
    let page = get_all(parse(include_str!("fixtures/staging/invoice-list.json"))).await;
    assert_eq!(page.data[0].remaining_amount, Some(dec!(181.5)));
    assert_eq!(page.data[0].is_storno, Some(false));

    let page = get_all(parse(include_str!("fixtures/invoice-list.json"))).await;
    let storno: Vec<_> = page.data.iter().map(|invoice| invoice.is_storno).collect();
    assert_eq!(storno, [None, None, Some(true)]);
    assert_eq!(page.data[2].gross_amount, Some(dec!(-6050)));
    assert_eq!(page.data[2].remaining_amount, Some(dec!(0)));
}

#[tokio::test]
async fn reads_a_list_row_without_optional_fields() {
    let page = get_all(json!({
        "first": 0,
        "last": 0,
        "recordsCount": 1,
        "data": [{
            "externalId": "inv",
            "series": "TST",
            "documentDate": 20260101,
            "status": "Draft",
            "currencyCode": "RON",
        }],
    }))
    .await;
    assert_eq!(page.data[0].external_id, "inv");
    assert_eq!(page.data[0].remaining_amount, None);
    assert_eq!(page.data[0].is_storno, None);
}
