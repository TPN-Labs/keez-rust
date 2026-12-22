mod common;

use common::*;
use keez_invoicing::{CreateItemRequest, Decimal, ItemFilterParams, MeasureUnit, PatchItemRequest};
use rust_decimal::dec;
use serde_json::json;

const ITEMS: &str = "/client-eid/items";

fn item() -> CreateItemRequest {
    CreateItemRequest {
        name: "Servicii".into(),
        category_external_id: "MISCSRV".into(),
        currency_code: "RON".into(),
        measure_unit_id: MeasureUnit::Hour,
        ..Default::default()
    }
}

#[tokio::test]
async fn creates_an_active_item_by_default() {
    let (server, client) = setup().await;
    mock(&server, "POST", ITEMS, 201, json!({"externalId": "new"})).await;

    assert_eq!(client.items().create(&item()).await.unwrap(), "new");
    assert_eq!(
        sent_body(&server).await,
        json!({
            "name": "Servicii",
            "categoryExternalId": "MISCSRV",
            "currencyCode": "RON",
            "measureUnitId": 5,
            "isActive": true,
        })
    );
}

#[tokio::test]
async fn creates_an_inactive_item_with_excise() {
    let (server, client) = setup().await;
    mock(&server, "POST", ITEMS, 201, json!({"externalId": "new"})).await;
    let item = CreateItemRequest {
        is_active: Some(false),
        has_excise: Some(true),
        excise_value: Some(dec!(0.123456)),
        ..item()
    };
    client.items().create(&item).await.unwrap();
    let body = sent_body(&server).await;
    assert_eq!(body["isActive"], false);
    assert_eq!(body["exciseValue"], 0.123456);
}

#[tokio::test]
async fn updates_an_item_without_inventing_fields() {
    let (server, client) = setup().await;
    mock(&server, "PUT", &format!("{ITEMS}/i-1"), 200, json!({})).await;
    client.items().update("i-1", &item()).await.unwrap();
    assert!(sent_body(&server).await.get("isActive").is_none());
}

#[tokio::test]
async fn patches_only_the_given_fields() {
    let (server, client) = setup().await;
    mock(&server, "PATCH", &format!("{ITEMS}/i-1"), 200, json!({})).await;
    let patch = PatchItemRequest {
        name: Some("Servicii zilnice".into()),
        measure_unit_id: Some(MeasureUnit::Day),
        ..Default::default()
    };
    client.items().patch("i-1", &patch).await.unwrap();
    assert_eq!(
        sent_body(&server).await,
        json!({"name": "Servicii zilnice", "measureUnitId": 4})
    );
}

#[tokio::test]
async fn reads_an_item() {
    let (server, client) = setup().await;
    let body = json!({
        "externalId": "i-1",
        "name": "Servicii",
        "code": null,
        "measureUnitId": 99,
        "lastPrice": 0.1,
        "isActive": true,
        "somethingNew": {},
    });
    mock(&server, "GET", &format!("{ITEMS}/i-1"), 200, body).await;

    let item = client.items().get_by_id("i-1").await.unwrap();
    assert_eq!(item.name, "Servicii");
    assert_eq!(item.code, None);
    assert_eq!(item.measure_unit_id, Some(MeasureUnit::Other(99)));
    assert_eq!(item.last_price, Some(dec!(0.1)));
    assert_eq!(item.excise_value, None::<Decimal>);
}

#[tokio::test]
async fn filters_items() {
    let (server, client) = setup().await;
    mock(
        &server,
        "GET",
        ITEMS,
        200,
        json!([{"externalId": "i", "name": "n"}]),
    )
    .await;
    let params = ItemFilterParams {
        offset: Some(0),
        count: Some(20),
        name: Some("Servicii & co".into()),
        code: Some("S1".into()),
        is_active: Some(false),
    };
    let page = client.items().get_all(Some(&params)).await.unwrap();
    assert_eq!(page.data.len(), 1);
    assert_eq!(page.records_count, None);
    assert_eq!(
        sent_query(&server).await,
        [
            ("offset".into(), "0".into()),
            ("count".into(), "20".into()),
            (
                "filter".into(),
                "name[like]:Servicii & co AND code:S1 AND isActive:false".into()
            ),
        ]
    );
}
