mod common;

use common::*;
use futures_util::{StreamExt, TryStreamExt, pin_mut};
use keez_invoicing::{
    Direction, Error, InvoiceFilterParams, InvoiceOrderProperty, InvoiceStatus, ItemCategory,
    ItemFilterParams, ItemOrderProperty, KeezClient, OrderBy,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const INVOICES: &str = "/client-eid/invoices";
const ITEMS: &str = "/client-eid/items";
const RESOURCES: [&str; 2] = [INVOICES, ITEMS];

/// Records that are valid as invoices and as items.
fn rows(count: usize) -> Vec<Value> {
    (0..count)
        .map(|index| {
            json!({
                "externalId": format!("row-{index}"),
                "name": "n",
                "series": "PDI",
                "documentDate": 20230423,
                "status": "Draft",
                "currencyCode": "RON",
            })
        })
        .collect()
}

/// Serves pages of `count` rows the way Keez does: invoices in an envelope,
/// items as a bare array.
async fn serve(server: &MockServer, resource: &'static str, count: usize) {
    let rows = rows(count);
    Mock::given(method("GET"))
        .and(path(format!("{API}{resource}")))
        .respond_with(move |request: &Request| {
            let param = |name| {
                let mut pairs = request.url.query_pairs();
                pairs.find_map(|(key, value)| (key == name).then(|| value.parse().unwrap()))
            };
            let offset: usize = param("offset").unwrap_or(0);
            let end = offset.saturating_add(param("count").unwrap_or(usize::MAX));
            let data: Vec<_> = rows.iter().take(end).skip(offset).collect();
            // -1 if there are no records.
            let last = rows.len().min(end) as i64 - 1;
            ResponseTemplate::new(200).set_body_json(match resource {
                INVOICES => json!({
                    "first": offset, "last": last, "recordsCount": rows.len(), "data": data,
                }),
                _ => json!(data),
            })
        })
        // So that a loop that never ends fails instead of running forever.
        .up_to_n_times(5)
        .mount(server)
        .await;
}

/// Iterates over all of `resource` and returns the external IDs.
async fn iterate(
    client: &KeezClient,
    resource: &str,
    offset: Option<u32>,
    count: Option<u32>,
    page_size: Option<u32>,
) -> Vec<Result<String, Error>> {
    if resource == INVOICES {
        let params = InvoiceFilterParams {
            offset,
            count,
            ..Default::default()
        };
        let rows = client.invoices().iterate(Some(&params), page_size);
        rows.map_ok(|row| row.external_id).collect().await
    } else {
        let params = ItemFilterParams {
            offset,
            count,
            ..Default::default()
        };
        let rows = client.items().iterate(Some(&params), page_size);
        rows.map_ok(|row| row.external_id).collect().await
    }
}

fn ids(range: std::ops::Range<usize>) -> Vec<String> {
    range.map(|index| format!("row-{index}")).collect()
}

/// Query strings received so far.
async fn queries(server: &MockServer) -> Vec<String> {
    let requests = api_requests(server).await;
    let queries = requests.iter().map(|r| r.url.query().unwrap_or_default());
    queries.map(str::to_owned).collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    let pairs = expected.iter();
    pairs.map(|&(k, v)| (k.into(), v.into())).collect()
}

/// Query parameters sent for `params`.
async fn invoice_query(params: InvoiceFilterParams) -> Vec<(String, String)> {
    let (server, client) = setup().await;
    serve(&server, INVOICES, 1).await;
    client.invoices().get_all(Some(&params)).await.unwrap();
    sent_query(&server).await
}

/// Query parameters sent for `params`.
async fn item_query(params: ItemFilterParams) -> Vec<(String, String)> {
    let (server, client) = setup().await;
    serve(&server, ITEMS, 1).await;
    client.items().get_all(Some(&params)).await.unwrap();
    sent_query(&server).await
}

fn assert_validation(error: &Error, message: &str) {
    assert!(matches!(error, Error::Validation { .. }), "{error:?}");
    assert_eq!(error.to_string(), message);
    assert_eq!(error.problems(), [message]);
}

#[tokio::test]
async fn sends_each_invoice_filter() {
    let none = InvoiceFilterParams::default;
    let cases = [
        (
            InvoiceFilterParams {
                status: Some(InvoiceStatus::Canceled),
                ..none()
            },
            "status:Canceled",
        ),
        (
            InvoiceFilterParams {
                from_date: Some(20230101),
                ..none()
            },
            "documentDate[gte]:20230101",
        ),
        (
            InvoiceFilterParams {
                to_date: Some(20231231),
                ..none()
            },
            "documentDate[lte]:20231231",
        ),
        (
            InvoiceFilterParams {
                series: Some("INV".into()),
                ..none()
            },
            "series:INV",
        ),
        (
            InvoiceFilterParams {
                partner_name: Some("A&B = C+D: Ș".into()),
                ..none()
            },
            "partnerName[like]:A&B = C+D: Ș",
        ),
    ];
    for (params, filter) in cases {
        assert_eq!(invoice_query(params).await, pairs(&[("filter", filter)]));
    }
}

#[tokio::test]
async fn sends_each_item_filter() {
    let none = ItemFilterParams::default;
    let cases = [
        (
            ItemFilterParams {
                name: Some("Test Item".into()),
                ..none()
            },
            "name[eq]:Test Item",
        ),
        (
            ItemFilterParams {
                code: Some("TI001".into()),
                ..none()
            },
            "code[eq]:TI001",
        ),
        (
            ItemFilterParams {
                category_external_id: Some(ItemCategory::Miscsrv),
                ..none()
            },
            "categoryExternalId[eq]:MISCSRV",
        ),
        (
            ItemFilterParams {
                currency_code: Some("RON".into()),
                ..none()
            },
            "currencyCode[eq]:RON",
        ),
        (
            ItemFilterParams {
                is_active: Some(false),
                ..none()
            },
            "isActive[eq]:false",
        ),
    ];
    for (params, filter) in cases {
        assert_eq!(item_query(params).await, pairs(&[("filter", filter)]));
    }
}

#[tokio::test]
async fn combines_all_invoice_parameters_in_order() {
    let params = InvoiceFilterParams {
        offset: Some(0),
        count: Some(50),
        status: Some(InvoiceStatus::Valid),
        from_date: Some(20250101),
        to_date: Some(20251231),
        series: Some("PDI".into()),
        partner_name: Some("Ion".into()),
        order: vec![
            OrderBy {
                property: InvoiceOrderProperty::DocumentDate,
                direction: Direction::Desc,
            },
            OrderBy {
                property: InvoiceOrderProperty::Number,
                direction: Direction::default(),
            },
        ],
    };
    assert_eq!(
        invoice_query(params).await,
        pairs(&[
            ("offset", "0"),
            ("count", "50"),
            (
                "filter",
                "status:Valid AND documentDate[gte]:20250101 AND documentDate[lte]:20251231 \
                 AND series:PDI AND partnerName[like]:Ion"
            ),
            ("order", "documentDate DESC,number ASC"),
        ])
    );
}

#[tokio::test]
async fn combines_all_item_parameters_in_order() {
    let params = ItemFilterParams {
        offset: Some(0),
        count: Some(20),
        name: Some("Servicii & co".into()),
        code: Some("S1".into()),
        category_external_id: Some(ItemCategory::Itsrv),
        currency_code: Some("EUR".into()),
        is_active: Some(true),
        order: vec![
            OrderBy {
                property: ItemOrderProperty::LastPrice,
                direction: Direction::Desc,
            },
            OrderBy {
                property: ItemOrderProperty::Name,
                direction: Direction::Asc,
            },
        ],
    };
    assert_eq!(
        item_query(params).await,
        pairs(&[
            ("offset", "0"),
            ("count", "20"),
            (
                "filter",
                "name[eq]:Servicii & co AND code[eq]:S1 AND categoryExternalId[eq]:ITSRV \
                 AND currencyCode[eq]:EUR AND isActive[eq]:true"
            ),
            ("order", "lastPrice DESC,name ASC"),
        ])
    );
}

#[tokio::test]
async fn order_properties_use_the_keez_names() {
    use InvoiceOrderProperty as Invoice;
    use ItemOrderProperty as Item;

    let invoice_properties = [
        (Invoice::Series, "series ASC"),
        (Invoice::Number, "number ASC"),
        (Invoice::DocumentDate, "documentDate ASC"),
        (Invoice::DueDate, "dueDate ASC"),
        (Invoice::CurrencyCode, "currencyCode ASC"),
        (Invoice::Status, "status ASC"),
        (Invoice::ClientName, "clientName ASC"),
        (Invoice::PartnerName, "partnerName ASC"),
    ];
    for (property, order) in invoice_properties {
        let params = InvoiceFilterParams {
            order: vec![OrderBy {
                property,
                direction: Direction::Asc,
            }],
            ..Default::default()
        };
        assert_eq!(invoice_query(params).await, pairs(&[("order", order)]));
    }

    let item_properties = [
        (Item::Name, "name ASC"),
        (Item::Code, "code ASC"),
        (Item::CurrencyCode, "currencyCode ASC"),
        (Item::IsActive, "isActive ASC"),
        (Item::LastPrice, "lastPrice ASC"),
        (Item::CategoryExternalId, "categoryExternalId ASC"),
        (Item::CategoryName, "categoryName ASC"),
    ];
    for (property, order) in item_properties {
        let params = ItemFilterParams {
            order: vec![OrderBy {
                property,
                direction: Direction::Asc,
            }],
            ..Default::default()
        };
        assert_eq!(item_query(params).await, pairs(&[("order", order)]));
    }
}

#[tokio::test]
async fn leaves_out_empty_filters() {
    let invoices = InvoiceFilterParams {
        series: Some(String::new()),
        partner_name: Some(String::new()),
        ..Default::default()
    };
    assert_eq!(invoice_query(invoices).await, []);

    let items = ItemFilterParams {
        name: Some(String::new()),
        code: Some(String::new()),
        category_external_id: Some("".into()),
        currency_code: Some(String::new()),
        is_active: Some(true),
        ..Default::default()
    };
    assert_eq!(
        item_query(items).await,
        pairs(&[("filter", "isActive[eq]:true")])
    );
}

#[tokio::test]
async fn rejects_filter_values_with_the_word_and() {
    let (server, client) = setup().await;
    for value in [
        "Rock and Roll",
        "AND",
        "și and",
        "And Co SRL",
        "SMITH AND, SONS",
        "a\tand\tb",
        "x AND isActive[eq]:false",
    ] {
        let params = InvoiceFilterParams {
            partner_name: Some(value.into()),
            ..Default::default()
        };
        let error = client.invoices().get_all(Some(&params)).await.unwrap_err();
        assert_validation(
            &error,
            "Invalid \"partner_name\" filter: \
             Keez filter values cannot contain the word \"and\"",
        );
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn names_the_filter_that_has_the_word_and() {
    let (server, client) = setup().await;
    let value = || Some("a and b".to_owned());
    let none = ItemFilterParams::default;
    let items = [
        (
            "name",
            ItemFilterParams {
                name: value(),
                ..none()
            },
        ),
        (
            "code",
            ItemFilterParams {
                code: value(),
                ..none()
            },
        ),
        (
            "category_external_id",
            ItemFilterParams {
                category_external_id: Some("a and b".into()),
                ..none()
            },
        ),
        (
            "currency_code",
            ItemFilterParams {
                currency_code: value(),
                ..none()
            },
        ),
    ];
    for (name, params) in items {
        let error = client.items().get_all(Some(&params)).await.unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with(&format!("Invalid \"{name}\" filter: ")),
            "{error}"
        );
    }
    let params = InvoiceFilterParams {
        series: value(),
        ..Default::default()
    };
    let error = client.invoices().get_all(Some(&params)).await.unwrap_err();
    assert!(error.to_string().starts_with("Invalid \"series\" filter: "));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn accepts_and_inside_a_word() {
    for value in ["Android", "brand", "and_x", "ȘAND ANDȚ", "and1"] {
        let params = ItemFilterParams {
            name: Some(value.into()),
            ..Default::default()
        };
        assert_eq!(
            item_query(params).await,
            pairs(&[("filter", &format!("name[eq]:{value}"))])
        );
    }
}

#[tokio::test]
async fn invoice_pages_keep_the_numbers_keez_sends() {
    let (server, client) = setup().await;
    let body = json!({"first": 7, "last": 7, "recordsCount": 42, "data": rows(1)});
    mock(&server, "GET", INVOICES, 200, body).await;

    let page = client.invoices().get_all(None).await.unwrap();
    assert_eq!(
        (page.first, page.last, page.records_count),
        (Some(7), Some(7), Some(42))
    );
    assert_eq!(page.data[0].number, None);
}

#[tokio::test]
async fn a_filter_that_matches_no_invoice_returns_an_empty_page() {
    let (server, client) = setup().await;
    // As staging answers it.
    let body = json!({"first": 0, "last": -1, "recordsCount": 0, "data": []});
    mock(&server, "GET", INVOICES, 200, body).await;

    let page = client.invoices().get_all(None).await.unwrap();
    assert_eq!(
        (page.first, page.last, page.records_count),
        (Some(0), None, Some(0))
    );
    assert!(page.data.is_empty());
}

/// Keez ignores a count of 0, and would return every record.
#[tokio::test]
async fn a_count_of_zero_is_rejected() {
    let (server, client) = setup().await;
    let invoices = InvoiceFilterParams {
        count: Some(0),
        ..Default::default()
    };
    let items = ItemFilterParams {
        count: Some(0),
        ..Default::default()
    };
    for error in [
        client.invoices().get_all(Some(&invoices)).await.err(),
        client.items().get_all(Some(&items)).await.err(),
    ] {
        assert_validation(
            &error.expect("a count of 0 is rejected"),
            "Invalid \"count\": expected a positive integer, got 0",
        );
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn item_pages_are_numbered_by_the_client() {
    // (rows, offset, count) and the expected (first, last, records_count)
    let cases = [
        ((5, None, None), (Some(0), Some(4), Some(5))),
        ((5, Some(2), None), (Some(2), Some(4), None)),
        ((5, None, Some(3)), (Some(0), Some(2), None)),
        ((5, Some(1), Some(2)), (Some(1), Some(2), None)),
        ((0, None, None), (Some(0), None, Some(0))),
        ((5, Some(9), Some(2)), (Some(9), None, None)),
    ];
    for ((rows, offset, count), expected) in cases {
        let (server, client) = setup().await;
        serve(&server, ITEMS, rows).await;
        let params = ItemFilterParams {
            offset,
            count,
            ..Default::default()
        };
        let page = client.items().get_all(Some(&params)).await.unwrap();
        assert_eq!((page.first, page.last, page.records_count), expected);
    }
}

#[tokio::test]
async fn items_without_params_are_numbered_too() {
    let (server, client) = setup().await;
    serve(&server, ITEMS, 2).await;
    let page = client.items().get_all(None).await.unwrap();
    assert_eq!(
        (page.first, page.last, page.records_count),
        (Some(0), Some(1), Some(2))
    );
}

#[tokio::test]
async fn iterates_page_by_page_until_a_short_page() {
    for resource in RESOURCES {
        let (server, client) = setup().await;
        serve(&server, resource, 250).await;
        let rows = iterate(&client, resource, None, None, None).await;
        let rows: Vec<_> = rows.into_iter().map(Result::unwrap).collect();
        assert_eq!(rows, ids(0..250));
        assert_eq!(
            queries(&server).await,
            [
                "offset=0&count=100",
                "offset=100&count=100",
                "offset=200&count=100"
            ]
        );
    }
}

#[tokio::test]
async fn a_full_last_page_is_followed_by_an_empty_one() {
    for resource in RESOURCES {
        let (server, client) = setup().await;
        serve(&server, resource, 4).await;
        let rows = iterate(&client, resource, None, None, Some(2)).await;
        assert_eq!(rows.len(), 4);
        assert_eq!(
            queries(&server).await,
            ["offset=0&count=2", "offset=2&count=2", "offset=4&count=2"]
        );
    }
}

#[tokio::test]
async fn an_empty_list_has_no_rows() {
    for resource in RESOURCES {
        let (server, client) = setup().await;
        serve(&server, resource, 0).await;
        let rows = iterate(&client, resource, None, None, None).await;
        assert!(rows.is_empty());
        assert_eq!(api_requests(&server).await.len(), 1);
    }
}

#[tokio::test]
async fn iteration_starts_at_the_offset() {
    for resource in RESOURCES {
        let (server, client) = setup().await;
        serve(&server, resource, 5).await;
        let rows = iterate(&client, resource, Some(3), None, Some(2)).await;
        let rows: Vec<_> = rows.into_iter().map(Result::unwrap).collect();
        assert_eq!(rows, ids(3..5));
    }
}

#[tokio::test]
async fn requests_a_page_only_when_its_rows_are_needed() {
    let (server, client) = setup().await;
    serve(&server, INVOICES, 250).await;
    let first: Vec<_> = client
        .invoices()
        .iterate(None, None)
        .take(5)
        .collect()
        .await;
    assert_eq!(first.len(), 5);
    assert_eq!(api_requests(&server).await.len(), 1);

    // Not even after the last row of a page.
    let (server, client) = setup().await;
    serve(&server, ITEMS, 6).await;
    let rows = client.items().iterate(None, Some(2));
    pin_mut!(rows);
    assert_eq!(api_requests(&server).await.len(), 0);
    rows.next().await.unwrap().unwrap();
    rows.next().await.unwrap().unwrap();
    assert_eq!(api_requests(&server).await.len(), 1);
    rows.next().await.unwrap().unwrap();
    assert_eq!(api_requests(&server).await.len(), 2);
}

#[tokio::test]
async fn an_error_ends_the_iteration() {
    for resource in RESOURCES {
        let (server, client) = setup().await;
        Mock::given(method("GET"))
            .and(query_param("offset", "100"))
            .respond_with(ResponseTemplate::new(400))
            .mount(&server)
            .await;
        serve(&server, resource, 250).await;

        let mut rows = iterate(&client, resource, None, None, None).await;
        assert_eq!(rows.len(), 101);
        let error = rows.pop().unwrap().unwrap_err();
        assert!(matches!(error, Error::Api(_)), "{error:?}");
        assert!(rows.iter().all(Result::is_ok));
        assert_eq!(api_requests(&server).await.len(), 2);
    }
}

#[tokio::test]
async fn iteration_rejects_a_count_and_an_empty_page() {
    for resource in RESOURCES {
        let (server, client) = setup().await;
        serve(&server, resource, 1).await;

        let rows = iterate(&client, resource, None, Some(5), None).await;
        assert_eq!(rows.len(), 1);
        assert_validation(
            rows[0].as_ref().unwrap_err(),
            "Invalid \"count\": use \"page_size\" to set how many records each request reads",
        );

        let rows = iterate(&client, resource, None, None, Some(0)).await;
        assert_eq!(rows.len(), 1);
        assert_validation(
            rows[0].as_ref().unwrap_err(),
            "Invalid \"page_size\": expected a positive integer, got 0",
        );
        assert!(server.received_requests().await.unwrap().is_empty());
    }
}

#[tokio::test]
async fn iteration_sends_the_filters_with_every_page() {
    let (server, client) = setup().await;
    serve(&server, INVOICES, 3).await;
    let mut params = InvoiceFilterParams {
        status: Some(InvoiceStatus::Valid),
        order: vec![OrderBy {
            property: InvoiceOrderProperty::DocumentDate,
            direction: Direction::Desc,
        }],
        ..Default::default()
    };
    // The stream borrows neither the parameters nor the resource client.
    let rows = client.invoices().iterate(Some(&params), Some(2));
    params.order.clear();
    drop(params);
    rows.try_collect::<Vec<_>>().await.unwrap();
    assert_eq!(
        queries(&server).await,
        [0, 2].map(|offset| format!(
            "offset={offset}&count=2&filter=status%3AValid&order=documentDate+DESC"
        ))
    );

    let (server, client) = setup().await;
    serve(&server, ITEMS, 3).await;
    let params = ItemFilterParams {
        is_active: Some(true),
        order: vec![OrderBy {
            property: ItemOrderProperty::Name,
            direction: Direction::Asc,
        }],
        ..Default::default()
    };
    let rows = client.items().iterate(Some(&params), Some(2));
    drop(params);
    rows.try_collect::<Vec<_>>().await.unwrap();
    assert_eq!(
        queries(&server).await,
        [0, 2].map(|offset| format!(
            "offset={offset}&count=2&filter=isActive%5Beq%5D%3Atrue&order=name+ASC"
        ))
    );
}

#[tokio::test]
async fn iteration_can_run_in_a_spawned_task() {
    let (server, client) = setup().await;
    serve(&server, INVOICES, 3).await;
    let task = tokio::spawn(async move {
        let rows = client.invoices().iterate(None, None);
        rows.try_collect::<Vec<_>>().await.unwrap().len()
    });
    assert_eq!(task.await.unwrap(), 3);
}
