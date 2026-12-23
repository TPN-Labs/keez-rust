mod common;

use common::*;
use keez_invoicing::{Error, MeasureUnit, PaymentType};
use serde_json::json;

const MEASURE_UNITS: &str = "/items/measure-unit";
const PAYMENT_TYPES: &str = "/invoices/payment-type";

#[tokio::test]
async fn lists_measure_units() {
    let (server, client) = setup().await;
    let body = json!([
        {
            "id": 1,
            "shortName": "Buc",
            "description": "Bucata",
            "isAdvanced": false,
            "shortNameEn": "Pcs",
            "descriptionEn": "Piece",
            "unCode": "H87",
            "displayOrder": 1,
        },
        {"id": 99},
    ]);
    mock(&server, "GET", MEASURE_UNITS, 200, body).await;

    let units = client.nomenclature().measure_units().await.unwrap();
    assert_eq!(units.len(), 2);
    assert_eq!(units[0].id, MeasureUnit::Piece);
    assert_eq!(units[0].short_name.as_deref(), Some("Buc"));
    assert_eq!(units[0].description.as_deref(), Some("Bucata"));
    assert_eq!(units[0].short_name_en.as_deref(), Some("Pcs"));
    assert_eq!(units[0].description_en.as_deref(), Some("Piece"));
    assert_eq!(units[0].un_code.as_deref(), Some("H87"));
    assert_eq!(units[0].is_advanced, Some(false));
    assert_eq!(units[0].display_order, Some(1));
    assert_eq!(units[1].id, MeasureUnit::Other(99));
    assert_eq!(units[1].short_name, None);

    let requests = api_requests(&server).await;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url.path(), format!("{API}{MEASURE_UNITS}"));
    assert_eq!(requests[0].headers["authorization"], "Bearer the-token");
}

#[tokio::test]
async fn lists_payment_types() {
    let (server, client) = setup().await;
    let body = json!([
        {
            "id": 3,
            "code": "Bank",
            "description": "Transfer bancar",
            "isAdvanced": false,
            "codeEn": "Bank",
            "descriptionEn": "Bank payment",
            "unCode": "42",
            "displayOrder": 1,
        },
        {"id": 99},
    ]);
    mock(&server, "GET", PAYMENT_TYPES, 200, body).await;

    let types = client.nomenclature().payment_types().await.unwrap();
    assert_eq!(types.len(), 2);
    assert_eq!(types[0].id, PaymentType::BankTransfer);
    assert_eq!(types[0].code.as_deref(), Some("Bank"));
    assert_eq!(types[0].description.as_deref(), Some("Transfer bancar"));
    assert_eq!(types[0].code_en.as_deref(), Some("Bank"));
    assert_eq!(types[0].description_en.as_deref(), Some("Bank payment"));
    assert_eq!(types[0].un_code.as_deref(), Some("42"));
    assert_eq!(types[0].is_advanced, Some(false));
    assert_eq!(types[0].display_order, Some(1));
    assert_eq!(types[1].id, PaymentType::Other(99));
    assert_eq!(types[1].code, None);

    let requests = api_requests(&server).await;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url.path(), format!("{API}{PAYMENT_TYPES}"));
}

#[tokio::test]
async fn an_answer_that_is_not_a_list_of_entries_is_an_error() {
    for body in [json!({"data": []}), json!([{"id": 1}, null]), json!([{}])] {
        let (server, client) = setup().await;
        mock(&server, "GET", MEASURE_UNITS, 200, body.clone()).await;
        mock(&server, "GET", PAYMENT_TYPES, 200, body.clone()).await;
        let nomenclature = client.nomenclature();

        let error = nomenclature.measure_units().await.unwrap_err();
        assert!(matches!(error, Error::Decode { .. }), "{body}: {error:?}");
        assert_eq!(error.operation(), Some("nomenclature.measure_units"));

        let error = nomenclature.payment_types().await.unwrap_err();
        assert!(matches!(error, Error::Decode { .. }), "{body}: {error:?}");
        assert_eq!(error.operation(), Some("nomenclature.payment_types"));
    }
}
