mod common;

use common::*;
use keez_invoicing::{
    DiscountType, InvoiceFilterParams, InvoiceLineItem, InvoiceRequest, InvoiceRequestV2,
    MeasureUnit, Partner, PaymentType, SendInvoiceEmailParams,
};
use rust_decimal::dec;
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, ResponseTemplate};

const INVOICES: &str = "/client-eid/invoices";

fn partner() -> Partner {
    Partner {
        is_legal_person: true,
        partner_name: "DIGITAL KEEZ SRL".into(),
        identification_number: Some("37888790".into()),
        country_code: Some("RO".into()),
        ..Default::default()
    }
}

fn invoice(items: Vec<InvoiceLineItem>) -> InvoiceRequestV2 {
    InvoiceRequestV2 {
        series: "SERIE".into(),
        number: None,
        document_date: 20260328,
        due_date: 20260328,
        currency_code: "RON".into(),
        exchange_rate: None,
        payment_type: PaymentType::BankTransfer,
        partner: partner(),
        items,
        vat_on_collection: false,
        comments: None,
    }
}

/// Asserts that `actual` has every field of `expected`, comparing numbers by value.
fn assert_contains(actual: &Value, expected: &Value) {
    match (actual, expected) {
        (Value::Object(actual), Value::Object(expected)) => {
            for (key, value) in expected {
                assert_contains(actual.get(key).unwrap_or_else(|| panic!("no {key}")), value);
            }
        }
        (Value::Number(actual), Value::Number(expected)) => {
            assert_eq!(actual.as_f64(), expected.as_f64());
        }
        _ => assert_eq!(actual, expected),
    }
}

/// Keez's documented example of value discounts on the lines.
#[tokio::test]
async fn totals_match_the_documented_discount_example() {
    let (server, client) = setup().await;
    mock(&server, "POST", INVOICES, 201, json!({"externalId": "inv"})).await;

    let line = InvoiceLineItem {
        item_external_id: "item".into(),
        discount_type: Some(DiscountType::Value),
        discount_value_on_net: Some(true),
        ..Default::default()
    };
    let request = invoice(vec![
        InvoiceLineItem {
            quantity: dec!(2),
            unit_price: dec!(10000),
            vat_percent: dec!(21),
            original_net_amount: dec!(20000),
            original_vat_amount: dec!(4200),
            net_amount: dec!(8000),
            vat_amount: dec!(1680),
            gross_amount: dec!(9680),
            discount_net_value: Some(dec!(12000)),
            discount_vat_value: Some(dec!(2520)),
            discount_gross_value: Some(dec!(14520)),
            ..line.clone()
        },
        InvoiceLineItem {
            quantity: dec!(1),
            unit_price: dec!(500),
            vat_percent: dec!(5),
            original_net_amount: dec!(500),
            original_vat_amount: dec!(25),
            net_amount: dec!(400),
            vat_amount: dec!(20),
            gross_amount: dec!(420),
            discount_net_value: Some(dec!(100)),
            discount_vat_value: Some(dec!(5)),
            discount_gross_value: Some(dec!(105)),
            ..line
        },
    ]);
    assert_eq!(client.invoices().create(&request).await.unwrap(), "inv");

    let body = sent_body(&server).await;
    assert_contains(
        &body,
        &json!({
            "series": "SERIE",
            "documentDate": 20260328,
            "dueDate": 20260328,
            "vatOnCollection": false,
            "currencyCode": "RON",
            "paymentTypeId": 3,
            "originalNetAmount": 20500,
            "originalVatAmount": 4225,
            "netAmount": 8400,
            "vatAmount": 1700,
            "grossAmount": 10100,
            "discountValueOnNet": true,
            "discountNetValue": 12100,
            "discountVatValue": 2525,
            "discountGrossValue": 14625,
            "partner": {
                "isLegalPerson": true,
                "partnerName": "DIGITAL KEEZ SRL",
                "identificationNumber": "37888790",
                "countryCode": "RO",
            },
        }),
    );
    let first = &body["invoiceDetails"][0];
    assert_eq!(first["measureUnitId"], 1);
    assert_eq!(first["discountType"], "Value");
    assert_eq!(first["unitPriceCurrency"], 10000);
    // Absent rather than null, and not needed on a RON invoice.
    for key in ["number", "comments", "exchangeRate", "netAmountCurrency"] {
        assert!(body.get(key).is_none(), "{key}");
    }
}

/// Keez's documented example of a foreign currency invoice.
#[tokio::test]
async fn adds_up_foreign_currency_amounts_exactly() {
    let (server, client) = setup().await;
    mock(&server, "PUT", &format!("{INVOICES}/inv"), 200, json!({})).await;

    let line = InvoiceLineItem {
        item_external_id: "item".into(),
        quantity: dec!(1),
        unit_price: dec!(0.1),
        net_amount: dec!(0.1),
        net_amount_currency: Some(dec!(0.02)),
        gross_amount: dec!(497.67),
        gross_amount_currency: Some(dec!(100)),
        ..Default::default()
    };
    let mut request = invoice(vec![
        line.clone(),
        InvoiceLineItem {
            net_amount: dec!(0.2),
            gross_amount: dec!(104.51),
            gross_amount_currency: None,
            ..line
        },
    ]);
    request.currency_code = "EUR".into();
    request.exchange_rate = Some(dec!(4.9767));
    client.invoices().update("inv", &request).await.unwrap();

    let requests = api_requests(&server).await;
    let text = String::from_utf8(requests[0].body.clone()).unwrap();
    // As written, not just as parsed: 0.1 + 0.2 must not become 0.30000000000000004.
    assert!(text.contains(r#""netAmount":0.3,"#), "{text}");
    let body = sent_body(&server).await;
    assert_eq!(body["exchangeRate"], 4.9767);
    assert_eq!(body["grossAmount"], 602.18);
    assert_eq!(body["netAmountCurrency"], 0.04);
    // The second line lacks it, so a total would be wrong.
    assert!(body.get("grossAmountCurrency").is_none());
    // A RON price must not pass for a EUR one.
    assert!(body["invoiceDetails"][0].get("unitPriceCurrency").is_none());
}

#[tokio::test]
async fn single_item_invoices_get_defaults_and_keep_the_partner_id() {
    let (server, client) = setup().await;
    mock(&server, "POST", INVOICES, 201, json!({"externalId": "inv"})).await;
    let request = InvoiceRequest {
        series: "SERIE".into(),
        document_date: None,
        due_date: Some(20991231),
        currency_code: "RON".into(),
        payment_type: PaymentType::Cash,
        partner: partner(),
        item_id: "item".into(),
        measure_unit_id: None,
        quantity: None,
        unit_price: dec!(100),
        unit_price_currency: None,
        vat_percent: dec!(21),
        original_net_amount: dec!(100),
        original_vat_amount: dec!(21),
        net_amount: dec!(100),
        vat_amount: dec!(21),
        gross_amount: dec!(121),
        excise_amount: None,
        vat_on_collection: false,
    };
    client.invoices().create(&request).await.unwrap();

    let body = sent_body(&server).await;
    let date = body["documentDate"].as_u64().unwrap();
    assert!((20260101..21000101).contains(&date), "{date}");
    assert_eq!(body["dueDate"], 20991231);
    assert_eq!(body["partner"]["identificationNumber"], "37888790");
    assert_eq!(body["grossAmount"], 121);
    assert_eq!(body["grossAmountCurrency"], 121);
    assert_contains(
        &body["invoiceDetails"][0],
        &json!({
            "itemExternalId": "item",
            "measureUnitId": 1,
            "quantity": 1,
            "unitPriceCurrency": 100,
            "exciseAmount": 0,
        }),
    );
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
}

#[tokio::test]
async fn lists_and_filters_invoices() {
    let (server, client) = setup().await;
    let body = json!({
        "first": 0, "last": 0, "recordsCount": 1,
        "data": [{
            "externalId": "inv", "series": "PDI", "number": null, "documentDate": 20230423,
            "status": "Draft", "currencyCode": "RON", "grossAmount": 119,
        }],
    });
    mock(&server, "GET", INVOICES, 200, body).await;
    let params = InvoiceFilterParams {
        count: Some(50),
        status: Some("Valid".into()),
        from_date: Some(20250101),
        to_date: Some(20251231),
        series: Some("PDI".into()),
        partner_name: Some("Ion".into()),
        ..Default::default()
    };
    let page = client.invoices().get_all(Some(&params)).await.unwrap();
    assert_eq!(page.records_count, Some(1));
    assert_eq!(page.data[0].number, None);
    assert_eq!(
        sent_query(&server).await,
        [
            ("count".into(), "50".into()),
            (
                "filter".into(),
                "status:Valid AND documentDate[gte]:20250101 AND documentDate[lte]:20251231 \
                 AND series:PDI AND partnerName[like]:Ion"
                    .into()
            ),
        ]
    );
}

#[tokio::test]
async fn lifecycle_operations_send_the_external_id() {
    for (verb, route) in [("DELETE", ""), ("POST", "/valid"), ("POST", "/canceled")] {
        let (server, client) = setup().await;
        // Keez does not promise a body for these.
        Mock::given(method(verb))
            .and(wiremock::matchers::path(format!("{API}{INVOICES}{route}")))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let invoices = client.invoices();
        match route {
            "" => invoices.delete("inv").await.unwrap(),
            "/valid" => invoices.validate("inv").await.unwrap(),
            _ => invoices.cancel("inv").await.unwrap(),
        }
        assert_eq!(sent_body(&server).await, json!({"externalId": "inv"}));
    }
}

#[tokio::test]
async fn submits_to_efactura() {
    for (body, expected) in [
        (
            json!({"uploadIndex": "up", "externalId": "ext"}),
            Some("up"),
        ),
        (json!({"uploadIndex": 42}), Some("42")),
        (json!({"externalId": "ext"}), Some("ext")),
        (json!({}), None),
        (json!("ok"), None),
    ] {
        let (server, client) = setup().await;
        let route = format!("{INVOICES}/efactura/submitted");
        mock(&server, "POST", &route, 200, body).await;
        let index = client.invoices().submit_efactura("inv").await.unwrap();
        assert_eq!(index.as_deref(), expected);
        assert_eq!(sent_body(&server).await, json!({"externalId": "inv"}));
    }
}

#[tokio::test]
async fn emails_an_invoice() {
    let full = SendInvoiceEmailParams {
        to: "a@example.com".into(),
        cc: vec!["b@example.com".into(), "c@example.com".into()],
        bcc: vec!["d@example.com".into()],
    };
    for (params, recipients) in [
        ("a@example.com".into(), json!({"to": "a@example.com"})),
        (
            full,
            json!({
                "to": "a@example.com",
                "cc": "b@example.com,c@example.com",
                "bcc": "d@example.com",
            }),
        ),
    ] {
        let (server, client) = setup().await;
        mock(&server, "POST", "/invoices/delivery", 200, json!({})).await;
        client.invoices().send_email(params, "inv").await.unwrap();
        assert_eq!(
            sent_body(&server).await,
            json!({
                "invoiceExternalId": "inv",
                "info": [{
                    "deliveryMethod": "Email",
                    "representationType": "Attachment",
                    "recipients": recipients,
                }],
            })
        );
    }
}

#[tokio::test]
async fn downloads_a_pdf() {
    let (server, client) = setup().await;
    let pdf = b"%PDF-1.7 \xff\x00".to_vec();
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(pdf.clone()))
        .mount(&server)
        .await;
    assert_eq!(client.invoices().download_pdf("inv").await.unwrap(), pdf);
    assert_eq!(
        api_requests(&server).await[0].url.path(),
        format!("{API}{INVOICES}/inv/pdf")
    );
}
