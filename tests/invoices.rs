mod common;

use common::*;
use keez_invoicing::{
    Decimal, DiscountType, InvoiceFilterParams, InvoiceLineItem, InvoicePartner, InvoiceRequestV2,
    InvoiceStorno, MeasureUnit, Partner, PartnerReference, PaymentType, SendInvoiceEmailParams,
};
use rust_decimal::dec;
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, ResponseTemplate};

const INVOICES: &str = "/client-eid/invoices";

/// The body that both `create` and `update` send for `request`.
async fn sent(request: &InvoiceRequestV2) -> Value {
    let (server, client) = setup().await;
    mock(&server, "POST", INVOICES, 201, json!({"externalId": "inv"})).await;
    client.invoices().create(request).await.unwrap();
    let created = sent_body(&server).await;

    let (server, client) = setup().await;
    mock(&server, "PUT", &format!("{INVOICES}/inv"), 200, json!({})).await;
    client.invoices().update("inv", request).await.unwrap();
    assert_eq!(sent_body(&server).await, created);
    created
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
    // Absent rather than null.
    for key in [
        "number",
        "comments",
        "exchangeRate",
        "storno",
        "supplierLocation",
        "discountType",
        "discountPercent",
    ] {
        assert!(body.get(key).is_none(), "{key}");
    }
}

#[tokio::test]
async fn adds_up_amounts_exactly() {
    let (server, client) = setup().await;
    mock(&server, "PUT", &format!("{INVOICES}/inv"), 200, json!({})).await;
    let request = invoice(vec![
        InvoiceLineItem {
            net_amount: dec!(0.1),
            ..line()
        },
        InvoiceLineItem {
            net_amount: dec!(0.2),
            ..line()
        },
    ]);
    client.invoices().update("inv", &request).await.unwrap();

    let requests = api_requests(&server).await;
    let text = String::from_utf8(requests[0].body.clone()).unwrap();
    // As written, not just as parsed: 0.1 + 0.2 must not become 0.30000000000000004.
    assert!(text.contains(r#""netAmount":0.3,"#), "{text}");
}

/// Sending them without the currency they are in would bill the wrong amounts.
#[tokio::test]
async fn currency_amounts_are_not_sent() {
    let amount = Some(dec!(20));
    let mut request = invoice(vec![InvoiceLineItem {
        unit_price_currency: amount,
        original_net_amount_currency: amount,
        original_vat_amount_currency: amount,
        net_amount_currency: amount,
        vat_amount_currency: amount,
        gross_amount_currency: amount,
        excise_amount_currency: amount,
        discount_net_value_currency: amount,
        discount_vat_value_currency: amount,
        discount_gross_value_currency: amount,
        ..line()
    }]);
    request.exchange_rate = Some(dec!(4.9767));

    let body = sent(&request).await;
    assert_eq!(body["exchangeRate"], 4.9767);
    for object in [&body, &body["invoiceDetails"][0]] {
        for key in object.as_object().unwrap().keys() {
            assert!(!key.ends_with("Currency"), "{key}");
        }
    }
}

#[tokio::test]
async fn sends_every_field_under_its_keez_name() {
    let request = InvoiceRequestV2 {
        number: Some(500),
        exchange_rate: Some(dec!(5)),
        vat_on_collection: true,
        comments: Some("PO 4711".into()),
        storno: Some(InvoiceStorno {
            series: "SERIE".into(),
            number: 10,
            date: 20240215,
        }),
        supplier_location: Some(false),
        discount_type: Some(DiscountType::Percent),
        discount_percent: Some(dec!(10)),
        discount_value_on_net: Some(true),
        ..invoice(vec![InvoiceLineItem {
            item_external_id: "item".into(),
            item_description: Some("Sprint 12".into()),
            measure_unit_id: MeasureUnit::Hour,
            quantity: dec!(2),
            unit_price: dec!(15),
            vat_percent: dec!(21),
            original_net_amount: dec!(30),
            original_vat_amount: dec!(6.3),
            net_amount: dec!(27),
            vat_amount: dec!(5.67),
            gross_amount: dec!(32.67),
            excise_amount: dec!(1.25),
            discount_type: Some(DiscountType::Percent),
            discount_percent: Some(dec!(10)),
            discount_value_on_net: Some(true),
            discount_net_value: Some(dec!(3)),
            discount_vat_value: Some(dec!(0.63)),
            discount_gross_value: Some(dec!(3.63)),
            ..Default::default()
        }])
    };
    let sent_line = json!({
        "itemExternalId": "item",
        "itemDescription": "Sprint 12",
        "measureUnitId": 5,
        "quantity": 2,
        "unitPrice": 15,
        "vatPercent": 21,
        "originalNetAmount": 30,
        "originalVatAmount": 6.3,
        "netAmount": 27,
        "vatAmount": 5.67,
        "grossAmount": 32.67,
        "exciseAmount": 1.25,
        "discountType": "Percent",
        "discountPercent": 10,
        "discountValueOnNet": true,
        "discountNetValue": 3,
        "discountVatValue": 0.63,
        "discountGrossValue": 3.63,
    });
    assert_eq!(
        sent(&request).await,
        json!({
            "series": "SERIE",
            "number": 500,
            "documentDate": 20260328,
            "dueDate": 20260328,
            "currencyCode": "RON",
            "exchangeRate": 5,
            "paymentTypeId": 3,
            "vatOnCollection": true,
            "comments": "PO 4711",
            "storno": {"series": "SERIE", "number": 10, "date": 20240215},
            "supplierLocation": false,
            "originalNetAmount": 30,
            "originalVatAmount": 6.3,
            "netAmount": 27,
            "vatAmount": 5.67,
            "grossAmount": 32.67,
            "exciseAmount": 1.25,
            "discountType": "Percent",
            "discountPercent": 10,
            "discountValueOnNet": true,
            "discountNetValue": 3,
            "discountVatValue": 0.63,
            "discountGrossValue": 3.63,
            "partner": {
                "isLegalPerson": true,
                "partnerName": "DIGITAL KEEZ SRL",
                "identificationNumber": "37888790",
                "countryCode": "RO",
            },
            "invoiceDetails": [sent_line],
        })
    );
}

#[tokio::test]
async fn amounts_are_rounded_half_away_from_zero() {
    for (amount, rounded) in [(dec!(1.005), 1.01), (dec!(-1.005), -1.01_f64)] {
        let request = invoice(vec![InvoiceLineItem {
            original_net_amount: amount * dec!(10),
            original_vat_amount: amount,
            net_amount: amount,
            vat_amount: amount,
            gross_amount: amount,
            excise_amount: amount,
            discount_net_value: Some(amount),
            discount_vat_value: Some(amount),
            discount_gross_value: Some(amount),
            ..line()
        }]);
        let body = sent(&request).await;
        for object in [&body, &body["invoiceDetails"][0]] {
            for key in [
                "originalVatAmount",
                "netAmount",
                "vatAmount",
                "grossAmount",
                "exciseAmount",
                "discountNetValue",
                "discountVatValue",
                "discountGrossValue",
            ] {
                assert_eq!(object[key], rounded, "{key}");
            }
            assert_eq!(object["originalNetAmount"], rounded.signum() * 10.05);
        }
    }
}

#[tokio::test]
async fn quantities_prices_and_percentages_are_not_rounded() {
    let request = invoice(vec![InvoiceLineItem {
        quantity: dec!(0.125),
        unit_price: dec!(248.835),
        vat_percent: dec!(20.555),
        discount_type: Some(DiscountType::Percent),
        discount_percent: Some(dec!(33.333)),
        ..line()
    }]);
    let sent_line = &sent(&request).await["invoiceDetails"][0];
    assert_eq!(sent_line["quantity"], 0.125);
    assert_eq!(sent_line["unitPrice"], 248.835);
    assert_eq!(sent_line["vatPercent"], 20.555);
    assert_eq!(sent_line["discountPercent"], 33.333);
}

#[tokio::test]
async fn totals_add_up_the_rounded_lines() {
    let unrounded = InvoiceLineItem {
        net_amount: dec!(9.99),
        vat_amount: dec!(2.0979),
        gross_amount: dec!(12.0879),
        ..line()
    };
    let request = invoice(vec![unrounded.clone(), unrounded.clone(), unrounded]);
    let body = sent(&request).await;
    assert_eq!(body["netAmount"], 29.97);
    // Not 6.29 and 36.26, the rounded sums.
    assert_eq!(body["vatAmount"], 6.3);
    assert_eq!(body["grossAmount"], 36.27);
}

#[tokio::test]
async fn discount_totals_count_lines_without_a_discount_as_zero() {
    let discounted = InvoiceLineItem {
        discount_type: Some(DiscountType::Percent),
        discount_percent: Some(dec!(25)),
        discount_net_value: Some(dec!(28.75)),
        ..line()
    };
    let body = sent(&invoice(vec![discounted, line()])).await;
    assert_eq!(body["discountNetValue"], 28.75);
    // No line has these, and only an invoice-wide discount has a type.
    for key in ["discountVatValue", "discountType", "discountPercent"] {
        assert!(body.get(key).is_none(), "{key}");
    }

    let body = sent(&invoice(vec![line()])).await;
    for key in body.as_object().unwrap().keys() {
        assert!(!key.starts_with("discount"), "{key}");
    }
    assert_eq!(body["exciseAmount"], 0);
}

#[tokio::test]
async fn the_discount_basis_defaults_to_the_one_the_discounted_lines_share() {
    let on = |basis| InvoiceLineItem {
        discount_type: Some(DiscountType::Value),
        discount_value_on_net: basis,
        ..line()
    };
    let not_discounted = InvoiceLineItem {
        discount_value_on_net: Some(false),
        ..line()
    };
    for (lines, given, expected) in [
        (vec![on(Some(true)), on(Some(true))], None, Some(true)),
        (vec![on(Some(false)), line()], None, Some(false)),
        (vec![on(Some(true)), not_discounted], None, Some(true)),
        (vec![on(Some(true)), on(Some(false))], None, None),
        (vec![on(Some(true)), on(None)], None, None),
        (vec![on(None)], None, None),
        (vec![line()], None, None),
        (vec![on(Some(true))], Some(false), Some(false)),
        (
            vec![on(Some(true)), on(Some(false))],
            Some(true),
            Some(true),
        ),
    ] {
        let request = InvoiceRequestV2 {
            discount_value_on_net: given,
            ..invoice(lines)
        };
        let body = sent(&request).await;
        let sent = body.get("discountValueOnNet").map(|v| v.as_bool().unwrap());
        assert_eq!(sent, expected, "{request:?}");
    }
}

#[tokio::test]
async fn a_storno_invoice_has_a_reference_and_negative_amounts() {
    let request = InvoiceRequestV2 {
        storno: Some(InvoiceStorno {
            series: "SERIE".into(),
            number: 10,
            date: 20240215,
        }),
        ..invoice(vec![InvoiceLineItem {
            quantity: dec!(-2),
            unit_price: dec!(50),
            original_net_amount: dec!(-100),
            original_vat_amount: dec!(-21),
            net_amount: dec!(-100),
            vat_amount: dec!(-21),
            gross_amount: dec!(-121),
            ..line()
        }])
    };
    let body = sent(&request).await;
    assert_eq!(
        body["storno"],
        json!({"series": "SERIE", "number": 10, "date": 20240215})
    );
    assert_eq!(body["netAmount"], -100);
    assert_eq!(body["grossAmount"], -121);
    assert_eq!(body["invoiceDetails"][0]["quantity"], -2);
    assert_eq!(body["invoiceDetails"][0]["unitPrice"], 50);
}

#[tokio::test]
async fn an_existing_partner_is_sent_as_its_id_only() {
    let reference = PartnerReference {
        external_id: "partner-1".into(),
    };
    for partner in [reference.into(), InvoicePartner::existing("partner-1")] {
        let request = InvoiceRequestV2 {
            partner,
            ..invoice(vec![line()])
        };
        assert_eq!(
            sent(&request).await["partner"],
            json!({"externalId": "partner-1"})
        );
    }
}

#[tokio::test]
async fn partner_details_are_sent_in_full() {
    let details = json!({
        "externalId": "partner-1",
        "isLegalPerson": true,
        "partnerName": "COMPANIE TEST",
        "registrationNumber": "J20/1234/2022",
        "identificationNumber": "12345678",
        "taxAttribute": "RO",
        "countryCode": "RO",
        "countryName": "România",
        "countyCode": "RO-B",
        "countyName": "Bucuresti",
        "cityName": "Sector 1",
        "addressDetails": "str. Ion Ionescu 60",
    });
    let partner: Partner = serde_json::from_value(details.clone()).unwrap();
    assert_eq!(partner.external_id.as_deref(), Some("partner-1"));
    let request = InvoiceRequestV2 {
        partner: partner.into(),
        ..invoice(vec![line()])
    };
    assert_eq!(sent(&request).await["partner"], details);
}

/// The request for a body of the Keez docs, without its header totals.
fn docs_request(body: &Value) -> InvoiceRequestV2 {
    let number = |value: &Value| -> Decimal { value.to_string().parse().unwrap() };
    let amount = |value: &Value| value.as_f64().map(|_| number(value));
    let date = |value: &Value| u32::try_from(value.as_u64().unwrap()).unwrap();
    let discount_type =
        |value: &Value| -> Option<DiscountType> { serde_json::from_value(value.clone()).unwrap() };
    let lines = body["invoiceDetails"].as_array().unwrap().iter();
    let lines = lines.map(|line| InvoiceLineItem {
        item_external_id: line["itemExternalId"].as_str().unwrap().into(),
        measure_unit_id: serde_json::from_value(line["measureUnitId"].clone()).unwrap(),
        quantity: number(&line["quantity"]),
        unit_price: number(&line["unitPrice"]),
        vat_percent: number(&line["vatPercent"]),
        original_net_amount: number(&line["originalNetAmount"]),
        original_vat_amount: number(&line["originalVatAmount"]),
        net_amount: number(&line["netAmount"]),
        vat_amount: number(&line["vatAmount"]),
        gross_amount: number(&line["grossAmount"]),
        discount_type: discount_type(&line["discountType"]),
        discount_percent: amount(&line["discountPercent"]),
        discount_value_on_net: line["discountValueOnNet"].as_bool(),
        discount_net_value: amount(&line["discountNetValue"]),
        discount_vat_value: amount(&line["discountVatValue"]),
        discount_gross_value: amount(&line["discountGrossValue"]),
        ..Default::default()
    });
    InvoiceRequestV2 {
        vat_on_collection: body["vatOnCollection"].as_bool().unwrap(),
        discount_type: discount_type(&body["discountType"]),
        discount_percent: amount(&body["discountPercent"]),
        storno: serde_json::from_value(body["storno"].clone()).unwrap(),
        ..InvoiceRequestV2::new(
            body["series"].as_str().unwrap(),
            date(&body["documentDate"]),
            date(&body["dueDate"]),
            body["currencyCode"].as_str().unwrap(),
            serde_json::from_value(body["paymentTypeId"].clone()).unwrap(),
            serde_json::from_value::<Partner>(body["partner"].clone()).unwrap(),
            lines.collect(),
        )
    }
}

/// `example_RON_RON_simplified.json` is left out: its lines have no amounts, which
/// [`InvoiceLineItem`] requires.
#[tokio::test]
async fn sends_the_examples_of_the_keez_docs() {
    for (name, text) in [
        (
            "RON_RON",
            include_str!("fixtures/keez-docs/example_RON_RON.json"),
        ),
        (
            "discount_details_percent",
            include_str!("fixtures/keez-docs/example_RON_RON_w_discount_details_percent.json"),
        ),
        (
            "discount_details_value",
            include_str!("fixtures/keez-docs/example_RON_RON_w_discount_details_value.json"),
        ),
        (
            "discount_header_percent",
            include_str!("fixtures/keez-docs/example_RON_RON_w_discount_header_percent.json"),
        ),
        (
            "discount_header_value_gross",
            include_str!("fixtures/keez-docs/example_RON_RON_w_discount_header_value_gross.json"),
        ),
        (
            "discount_header_value_net",
            include_str!("fixtures/keez-docs/example_RON_RON_w_discount_header_value_net.json"),
        ),
        (
            "storno",
            include_str!("fixtures/keez-docs/example_storno.json"),
        ),
    ] {
        let mut example: Value = serde_json::from_str(text).unwrap();
        // The docs have these as strings, but they are numbers elsewhere.
        if let Some(storno) = example.get_mut("storno") {
            for key in ["number", "date"] {
                storno[key] = storno[key].as_str().unwrap().parse::<u64>().unwrap().into();
            }
        }
        let body = sent(&docs_request(&example)).await;

        // The crate always sends the excise amounts, and leaves out what the docs set to null.
        let add_excise = |object: &mut Value| {
            let fields = object.as_object_mut().unwrap();
            fields.insert("exciseAmount".into(), json!(0));
            fields.retain(|_, value| !value.is_null());
        };
        add_excise(&mut example);
        for line in example["invoiceDetails"].as_array_mut().unwrap() {
            add_excise(line);
        }
        assert_eq!(body, example, "{name}");
    }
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
