mod common;

use common::*;
use keez_invoicing::{
    AllItemsResponse, CreateItemRequest, Decimal, Error, ItemCategory, ItemFilterParams,
    ItemResponse, MeasureUnit, PatchItemRequest, UpdateItemRequest,
};
use rust_decimal::dec;
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, ResponseTemplate};

const ITEMS: &str = "/client-eid/items";

fn item() -> CreateItemRequest {
    CreateItemRequest {
        name: "Servicii".into(),
        category_external_id: ItemCategory::Miscsrv,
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

/// Keez saved the item, so this must not look like a rejected or unreadable answer.
#[tokio::test]
async fn an_accepted_item_without_an_id_is_an_api_error() {
    for body in [
        "{}",
        r#"{"externalId":""}"#,
        r#"{"externalId":null}"#,
        "null",
        "",
    ] {
        let (server, client) = setup().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(201).set_body_string(body))
            .mount(&server)
            .await;
        let error = client.items().create(&item()).await.unwrap_err();
        assert!(matches!(error, Error::Api(_)), "{body}: {error:?}");
        assert_eq!(
            error.to_string(),
            "Keez accepted the item but did not return its external ID"
        );
        assert_eq!(error.operation(), Some("items.create"));
        assert_eq!(error.status().unwrap(), 201);
    }
}

#[tokio::test]
async fn creates_an_item_with_a_chosen_id() {
    let (server, client) = setup().await;
    // Keez does not repeat the ID in its answer.
    mock(
        &server,
        "PUT",
        &format!("{ITEMS}/my%3Fitem"),
        200,
        json!({}),
    )
    .await;

    let id = client.items().create_with_id("my?item", &item()).await;
    assert_eq!(id.unwrap(), "my?item");
    assert_eq!(
        sent_body(&server).await,
        json!({
            "externalId": "my?item",
            "name": "Servicii",
            "categoryExternalId": "MISCSRV",
            "currencyCode": "RON",
            "measureUnitId": 5,
            "isActive": true,
        })
    );
}

#[tokio::test]
async fn creates_an_inactive_item_with_a_chosen_id() {
    let (server, client) = setup().await;
    mock(&server, "PUT", &format!("{ITEMS}/i-1"), 200, json!({})).await;
    let item = CreateItemRequest {
        is_active: Some(false),
        ..item()
    };
    client.items().create_with_id("i-1", &item).await.unwrap();
    assert_eq!(sent_body(&server).await["isActive"], false);
}

fn replacement() -> UpdateItemRequest {
    UpdateItemRequest {
        name: "Vin rosu".into(),
        code: Some("VIN001".into()),
        category_external_id: ItemCategory::GoodsAlco,
        currency_code: "RON".into(),
        measure_unit_id: MeasureUnit::Liter,
        is_active: false,
        has_excise: Some(true),
        excise_value: Some(dec!(1.25)),
        is_stockable: Some(true),
    }
}

#[tokio::test]
async fn updates_an_item() {
    let (server, client) = setup().await;
    mock(&server, "PUT", &format!("{ITEMS}/i-1"), 200, json!({})).await;
    client.items().update("i-1", &replacement()).await.unwrap();
    assert_eq!(
        sent_body(&server).await,
        json!({
            "name": "Vin rosu",
            "code": "VIN001",
            "categoryExternalId": "GOODS_ALCO",
            "currencyCode": "RON",
            "measureUnitId": 11,
            "isActive": false,
            "hasExcise": true,
            "exciseValue": 1.25,
            "isStockable": true,
        })
    );
}

#[tokio::test]
async fn an_update_leaves_out_unset_fields() {
    let (server, client) = setup().await;
    mock(&server, "PUT", &format!("{ITEMS}/i-1"), 200, json!({})).await;
    let item = UpdateItemRequest {
        code: None,
        has_excise: None,
        excise_value: None,
        is_stockable: None,
        ..replacement()
    };
    client.items().update("i-1", &item).await.unwrap();
    assert_eq!(
        sent_body(&server).await,
        json!({
            "name": "Vin rosu",
            "categoryExternalId": "GOODS_ALCO",
            "currencyCode": "RON",
            "measureUnitId": 11,
            "isActive": false,
        })
    );
}

/// Patches an item whose current state is `current`, and returns the body of the PATCH.
async fn patch_body(current: Value, patch: &PatchItemRequest) -> Value {
    let (server, client) = setup().await;
    let route = format!("{ITEMS}/i-1");
    mock(&server, "GET", &route, 200, current).await;
    mock(&server, "PATCH", &route, 200, json!({})).await;

    client.items().patch("i-1", patch).await.unwrap();

    let requests = api_requests(&server).await;
    let methods: Vec<_> = requests.iter().map(|r| r.method.as_str()).collect();
    assert_eq!(methods, ["GET", "PATCH"]);
    requests[1].body_json().unwrap()
}

#[tokio::test]
async fn patches_each_field_with_the_current_unit() {
    let none = PatchItemRequest::default;
    for (patch, field, value) in [
        (
            PatchItemRequest {
                name: Some("Servicii zilnice".into()),
                ..none()
            },
            "name",
            json!("Servicii zilnice"),
        ),
        (
            PatchItemRequest {
                code: Some("NEW001".into()),
                ..none()
            },
            "code",
            json!("NEW001"),
        ),
        (
            PatchItemRequest {
                category_external_id: Some(ItemCategory::Itsrv),
                ..none()
            },
            "categoryExternalId",
            json!("ITSRV"),
        ),
        (
            PatchItemRequest {
                currency_code: Some("EUR".into()),
                ..none()
            },
            "currencyCode",
            json!("EUR"),
        ),
        (
            PatchItemRequest {
                is_active: Some(false),
                ..none()
            },
            "isActive",
            json!(false),
        ),
        (
            PatchItemRequest {
                has_excise: Some(false),
                ..none()
            },
            "hasExcise",
            json!(false),
        ),
        (
            PatchItemRequest {
                excise_value: Some(Decimal::ZERO),
                ..none()
            },
            "exciseValue",
            json!(0),
        ),
        (
            PatchItemRequest {
                is_stockable: Some(false),
                ..none()
            },
            "isStockable",
            json!(false),
        ),
    ] {
        let current = json!({"externalId": "i-1", "name": "Servicii", "measureUnitId": 5});
        let mut expected = json!({"measureUnitId": 5});
        expected[field] = value;
        assert_eq!(patch_body(current, &patch).await, expected);
    }
}

#[tokio::test]
async fn patches_an_item_without_a_unit_with_a_placeholder() {
    let patch = PatchItemRequest {
        is_active: Some(false),
        ..Default::default()
    };
    assert_eq!(
        patch_body(json!({"externalId": "i-1", "name": "Servicii"}), &patch).await,
        json!({"isActive": false, "measureUnitId": 1})
    );
}

#[tokio::test]
async fn an_empty_patch_sends_nothing() {
    let (server, client) = setup().await;
    let patch = PatchItemRequest::default();
    let error = client.items().patch("i-1", &patch).await.unwrap_err();
    let message = "The item patch contains no supported fields to change";
    assert!(matches!(error, Error::Validation { .. }), "{error:?}");
    assert_eq!(error.to_string(), message);
    assert_eq!(error.problems(), [message]);
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_failed_patch_names_the_request_that_failed() {
    let route = format!("{ITEMS}/i-1");
    let patch = PatchItemRequest {
        is_active: Some(false),
        ..Default::default()
    };

    let (server, client) = setup().await;
    mock(&server, "GET", &route, 404, json!({"Message": "Lipsa"})).await;
    let error = client.items().patch("i-1", &patch).await.unwrap_err();
    assert_eq!(error.operation(), Some("items.get_by_id"));
    assert_eq!(error.to_string(), "Failed to get item by ID: Lipsa");
    assert_eq!(api_requests(&server).await.len(), 1);

    let (server, client) = setup().await;
    let current = json!({"externalId": "i-1", "name": "Servicii"});
    mock(&server, "GET", &route, 200, current).await;
    mock(&server, "PATCH", &route, 400, json!({"Message": "Invalid"})).await;
    let error = client.items().patch("i-1", &patch).await.unwrap_err();
    assert_eq!(error.operation(), Some("items.patch"));
    assert_eq!(error.to_string(), "Failed to patch item: Invalid");
}

fn assert_recorded(item: &ItemResponse) {
    assert_eq!(item.external_id, "ITEM_EXTERNAL_ID");
    assert_eq!(item.name, "Contract test item");
    assert_eq!(item.code.as_deref(), Some("CT_ITEM"));
    assert_eq!(item.category_external_id, Some(ItemCategory::Miscsrv));
    assert_eq!(item.category_name.as_deref(), Some("Servicii diverse"));
    assert_eq!(item.currency_code.as_deref(), Some("RON"));
    assert_eq!(item.measure_unit_id, Some(MeasureUnit::Piece));
    assert_eq!(item.is_active, Some(true));
    assert_eq!(item.is_stockable, Some(false));
}

#[test]
fn reads_items_as_staging_sends_them() {
    let item = include_str!("fixtures/staging/item.json");
    assert_recorded(&serde_json::from_str(item).unwrap());

    let list = include_str!("fixtures/staging/item-list.json");
    let list: AllItemsResponse = serde_json::from_str(list).unwrap();
    assert_eq!(list.data.len(), 1);
    assert_recorded(&list.data[0]);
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
