mod common;

use std::time::Duration;

use common::*;
use keez_invoicing::{
    CreateItemRequest, Environment, Error, ErrorDetail, InvoiceRequestV2, ItemCategory, KeezClient,
    MeasureUnit, Partner, PatchItemRequest, PaymentType, UpdateItemRequest,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// All but `items.patch`, which first reads the item and fails there; see `tests/items.rs`.
const OPERATIONS: [(&str, &str); 17] = [
    ("invoices.get_all", "Failed to get all invoices"),
    ("invoices.get_by_id", "Failed to get invoice details"),
    ("invoices.create", "Failed to create invoice"),
    ("invoices.update", "Failed to update invoice"),
    ("invoices.delete", "Failed to delete invoice"),
    ("invoices.validate", "Failed to validate invoice"),
    ("invoices.cancel", "Failed to cancel invoice"),
    (
        "invoices.submit_efactura",
        "Failed to submit invoice to eFactura",
    ),
    ("invoices.send_email", "Failed to send invoice email"),
    ("invoices.download_pdf", "Failed to download invoice PDF"),
    ("items.get_all", "Failed to get all items"),
    ("items.get_by_id", "Failed to get item by ID"),
    ("items.create", "Failed to create item"),
    ("items.create_with_id", "Failed to create item"),
    ("items.update", "Failed to update item"),
    ("nomenclature.measure_units", "Failed to get measure units"),
    ("nomenclature.payment_types", "Failed to get payment types"),
];

/// Operations that put an ID in the URL.
const PATH_ID_OPERATIONS: [&str; 7] = [
    "invoices.get_by_id",
    "invoices.update",
    "invoices.download_pdf",
    "items.get_by_id",
    "items.create_with_id",
    "items.update",
    "items.patch",
];

/// Operations that put an ID in the request body.
const BODY_ID_OPERATIONS: [&str; 5] = [
    "invoices.delete",
    "invoices.validate",
    "invoices.cancel",
    "invoices.submit_efactura",
    "invoices.send_email",
];

fn invoice() -> InvoiceRequestV2 {
    InvoiceRequestV2 {
        series: "INV".into(),
        number: None,
        document_date: 20260101,
        due_date: 20260131,
        currency_code: "RON".into(),
        exchange_rate: None,
        payment_type: PaymentType::BankTransfer,
        partner: Partner::default(),
        items: vec![],
        vat_on_collection: false,
        comments: None,
    }
}

fn replacement_item() -> UpdateItemRequest {
    UpdateItemRequest {
        name: "Servicii".into(),
        code: None,
        category_external_id: ItemCategory::Miscsrv,
        currency_code: "RON".into(),
        measure_unit_id: MeasureUnit::Hour,
        is_active: true,
        has_excise: None,
        excise_value: None,
        is_stockable: None,
    }
}

/// Runs the operation called `name`, with `id` if it takes one.
async fn call(client: &KeezClient, name: &str, id: &str) -> Result<(), Error> {
    let (invoices, items) = (client.invoices(), client.items());
    let nomenclature = client.nomenclature();
    let item = CreateItemRequest::default();
    let patch = PatchItemRequest {
        is_active: Some(false),
        ..Default::default()
    };
    match name {
        "invoices.get_all" => invoices.get_all(None).await.map(drop),
        "invoices.get_by_id" => invoices.get_by_id(id).await.map(drop),
        "invoices.create" => invoices.create(&invoice()).await.map(drop),
        "invoices.update" => invoices.update(id, &invoice()).await,
        "invoices.delete" => invoices.delete(id).await,
        "invoices.validate" => invoices.validate(id).await,
        "invoices.cancel" => invoices.cancel(id).await,
        "invoices.submit_efactura" => invoices.submit_efactura(id).await.map(drop),
        "invoices.send_email" => invoices.send_email("a@example.com", id).await,
        "invoices.download_pdf" => invoices.download_pdf(id).await.map(drop),
        "items.get_all" => items.get_all(None).await.map(drop),
        "items.get_by_id" => items.get_by_id(id).await.map(drop),
        "items.create" => items.create(&item).await.map(drop),
        "items.create_with_id" => items.create_with_id(id, &item).await.map(drop),
        "items.update" => items.update(id, &replacement_item()).await,
        "items.patch" => items.patch(id, &patch).await,
        "nomenclature.measure_units" => nomenclature.measure_units().await.map(drop),
        "nomenclature.payment_types" => nomenclature.payment_types().await.map(drop),
        _ => panic!("unknown operation {name}"),
    }
}

/// A client whose API requests are all answered with `response`.
async fn answering(response: ResponseTemplate) -> (MockServer, KeezClient) {
    let (server, client) = setup().await;
    Mock::given(path_regex(format!("^{API}/")))
        .respond_with(response)
        .mount(&server)
        .await;
    (server, client)
}

/// The error for an invoice that Keez rejects with `status` and `body`.
async fn rejection(status: u16, body: &str) -> Error {
    let response = ResponseTemplate::new(status).set_body_raw(body, "application/json");
    let (_server, client) = answering(response).await;
    client.invoices().create(&invoice()).await.unwrap_err()
}

fn cut_off_client(response: &'static str) -> KeezClient {
    KeezClient::builder("app-id", "client-eid", "s3cret", Environment::Staging)
        .base_url(cut_off_server(response))
        .max_retries(0)
        .build()
        .unwrap()
}

fn assert_no_credentials(value: &impl std::fmt::Debug, display: &str) {
    for output in [
        format!("{value:?}"),
        format!("{value:#?}"),
        display.to_owned(),
    ] {
        assert!(!output.contains("s3cret"), "{output}");
        assert!(!output.contains("the-token"), "{output}");
    }
}

#[tokio::test]
async fn every_operation_reports_the_fields_of_the_keez_error() {
    let body = json!({
        "Code": "401",
        "Message": "Nu aveti drepturi suficiente",
        "Id": "f1c6b834d26141fbad0282f165a015ae",
        "Moment": "2026-01-15T10:00:00",
    });
    let (_server, client) = answering(ResponseTemplate::new(401).set_body_json(&body)).await;
    for (name, failure) in OPERATIONS {
        let error = call(&client, name, "id-1").await.unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("{failure}: Nu aveti drepturi suficiente")
        );
        assert_eq!(error.operation(), Some(name));
        assert_eq!(error.status().unwrap(), 401);
        assert!(error.problems().is_empty());
        let Error::Api(error) = error else {
            panic!("{error:?}")
        };
        assert_eq!(error.operation, name);
        assert_eq!(error.status.unwrap(), 401);
        assert_eq!(error.code.as_deref(), Some("401"));
        assert_eq!(
            error.error_id.as_deref(),
            Some("f1c6b834d26141fbad0282f165a015ae")
        );
        assert_eq!(error.moment.as_deref(), Some("2026-01-15T10:00:00"));
        assert!(error.details.is_empty());
        assert_eq!(error.response_body.as_ref(), Some(&body));
    }
}

#[tokio::test]
async fn every_operation_reports_a_missing_answer_as_a_network_error() {
    let client = cut_off_client("");
    for (name, failure) in OPERATIONS {
        let error = call(&client, name, "id-1").await.unwrap_err();
        assert!(matches!(error, Error::Network { .. }), "{error:?}");
        assert_eq!(error.operation(), Some(name));
        assert_eq!(error.status(), None);
        assert!(error.to_string().starts_with(&format!("{failure}: ")));
        assert!(std::error::Error::source(&error).is_some());
    }
}

#[tokio::test]
async fn a_body_lost_after_the_status_is_a_network_error_with_that_status() {
    for (response, status) in [
        ("HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n{", 200),
        (
            "HTTP/1.1 400 Bad Request\r\nContent-Length: 1000\r\n\r\n{",
            400,
        ),
    ] {
        let client = cut_off_client(response);
        let error = client.invoices().create(&invoice()).await.unwrap_err();
        assert!(matches!(error, Error::Network { .. }), "{error:?}");
        assert_eq!(error.status().unwrap(), status);
    }
}

#[tokio::test]
async fn reads_the_entries_of_errors() {
    let body = json!({
        "Message": "Validare esuata",
        "errors": [{"code": "X1", "message": "dueDate"}, {"code": 7}, "series", null, {}],
    });
    let Error::Api(error) = rejection(400, &body.to_string()).await else {
        panic!("not an API error")
    };
    let details: Vec<_> = error
        .details
        .iter()
        .map(|ErrorDetail { code, message, .. }| (code.as_deref(), message.as_deref()))
        .collect();
    assert_eq!(
        details,
        [
            (Some("X1"), Some("dueDate")),
            (Some("7"), None),
            (None, Some("series")),
        ]
    );
}

#[tokio::test]
async fn a_numeric_code_is_kept_as_text() {
    let Error::Api(error) = rejection(500, r#"{"Code": 500, "Message": "x"}"#).await else {
        panic!("not an API error")
    };
    assert_eq!(error.code.as_deref(), Some("500"));
}

#[tokio::test]
async fn unexpected_error_bodies_leave_the_fields_unset() {
    let odd = r#"{"Code":{},"Id":null,"Moment":[],"errors":"X1"}"#;
    for (body, expected) in [
        ("<h1>Bad Gateway</h1>", json!("<h1>Bad Gateway</h1>")),
        (odd, serde_json::from_str(odd).unwrap()),
        ("[1]", json!([1])),
    ] {
        let Error::Api(error) = rejection(400, body).await else {
            panic!("not an API error")
        };
        assert_eq!(error.response_body, Some(expected));
        assert_eq!(
            (error.code, error.error_id, error.moment),
            Default::default()
        );
        assert!(error.details.is_empty());
    }
}

#[tokio::test]
async fn messages_say_what_keez_answered() {
    let cases: [(Value, &str); 9] = [
        (
            json!({
                "Message": "Erori de validare;Articolul (x) nu exista!",
                "errors": [{"message": "Articolul (x) nu exista!"}],
            }),
            "Erori de validare;Articolul (x) nu exista!",
        ),
        (
            json!({
                "Message": "Validare esuata",
                "errors": [{"code": "X1", "message": "dueDate"}, {"message": "series"}],
            }),
            "Validare esuata: dueDate; series",
        ),
        (
            json!({
                "Message": "Erori de validare;Factura nu exista!",
                "errors": [{"message": "Factura nu exista!"}, {"message": "Alta eroare"}],
            }),
            "Erori de validare;Factura nu exista!: Alta eroare",
        ),
        // Contained in the message, but only as a part of another reason.
        (
            json!({
                "Message": "Erori de validare;Cota invalida la linia 10",
                "errors": [{"message": "Cota invalida la linia 1"}],
            }),
            "Erori de validare;Cota invalida la linia 10: Cota invalida la linia 1",
        ),
        (
            json!({"Message": "Validare esuata", "errors": "X1"}),
            "Validare esuata",
        ),
        // An entry without a message is shown whole, so that nothing is lost.
        (
            json!({"Message": "Validare esuata", "errors": [null, {"code": "X1"}, "dueDate"]}),
            r#"Validare esuata: {"code":"X1"}; dueDate"#,
        ),
        (
            json!({"errors": [{"message": "dueDate"}]}),
            r#"{"errors":[{"message":"dueDate"}]}"#,
        ),
        (
            json!({"Code": "500", "Message": " "}),
            r#"{"Code":"500","Message":" "}"#,
        ),
        (json!({"Message": 5}), r#"{"Message":5}"#),
    ];
    for (body, reason) in cases {
        let error = rejection(400, &body.to_string()).await;
        assert_eq!(
            error.to_string(),
            format!("Failed to create invoice: {reason}")
        );
    }
}

#[tokio::test]
async fn messages_fall_back_to_the_body_and_then_the_status() {
    for (body, reason) in [
        (" <h1>Bad Gateway</h1>\n", "<h1>Bad Gateway</h1>"),
        ("", "400 Bad Request"),
        (" ", "400 Bad Request"),
        ("{}", "400 Bad Request"),
        ("[]", "400 Bad Request"),
        ("null", "400 Bad Request"),
    ] {
        let error = rejection(400, body).await;
        assert_eq!(
            error.to_string(),
            format!("Failed to create invoice: {reason}"),
            "{body:?}"
        );
    }
}

#[tokio::test]
async fn an_unreadable_answer_to_a_successful_request_is_a_decode_error() {
    for name in [
        "invoices.get_all",
        "invoices.get_by_id",
        "invoices.create",
        "items.get_all",
        "items.get_by_id",
        "items.create",
        "nomenclature.measure_units",
        "nomenclature.payment_types",
    ] {
        let (_server, client) =
            answering(ResponseTemplate::new(201).set_body_string("maintenance")).await;
        let failure = OPERATIONS.iter().find(|(n, _)| *n == name).unwrap().1;
        let error = call(&client, name, "id-1").await.unwrap_err();
        assert!(matches!(error, Error::Decode { .. }), "{error:?}");
        assert_eq!(error.operation(), Some(name));
        assert_eq!(error.status().unwrap(), 201);
        assert_eq!(
            error.to_string(),
            format!(
                "{failure}: Keez returned an unexpected response (HTTP 201): \
                 expected value at line 1 column 1"
            )
        );
    }
}

#[tokio::test]
async fn unusable_ids_are_rejected_before_any_request() {
    let (server, client) = answering(ResponseTemplate::new(200).set_body_json(json!({}))).await;
    for name in PATH_ID_OPERATIONS {
        for id in ["", " ", ".", "..", "a/b", "a\\b"] {
            let error = call(&client, name, id).await.unwrap_err();
            assert!(matches!(error, Error::Validation { .. }), "{name} {id:?}");
            assert_eq!(error.to_string(), format!("Invalid external ID: {id:?}"));
            assert_eq!(error.status(), None);
            assert_eq!(error.operation(), None);
        }
    }
    for name in BODY_ID_OPERATIONS {
        for id in ["", " "] {
            let error = call(&client, name, id).await.unwrap_err();
            assert_eq!(error.to_string(), format!("Invalid external ID: {id:?}"));
        }
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn ids_in_a_body_can_contain_any_character() {
    let (_server, client) = answering(ResponseTemplate::new(200).set_body_json(json!({}))).await;
    for name in BODY_ID_OPERATIONS {
        call(&client, name, "a/b").await.unwrap();
    }
}

#[test]
fn client_options_are_checked_together() {
    let error = KeezClient::builder(" ", "../tenant", "", Environment::Live)
        .base_url("not a url")
        .timeout(Some(Duration::ZERO))
        .build()
        .unwrap_err();
    let problems = [
        "application_id must be a non-empty string",
        r#"Invalid client EID: "../tenant""#,
        "secret must be a non-empty string",
        "timeout must be longer than zero, or None for no limit",
        r#"Invalid base URL "not a url": relative URL without a base"#,
    ];
    assert!(matches!(error, Error::Validation { .. }));
    assert_eq!(error.problems(), problems);
    assert_eq!(
        error.to_string(),
        format!("Invalid KeezClient options: {}", problems.join("; "))
    );
}

#[test]
fn a_blank_client_eid_is_rejected() {
    let error = KeezClient::new("app", " ", "s3cret", Environment::Live).unwrap_err();
    assert_eq!(error.problems(), ["client_eid must be a non-empty string"]);
    assert_no_credentials(&error, &error.to_string());
}

#[tokio::test]
async fn token_errors_do_not_reveal_credentials() {
    for (status, body, message) in [
        (
            400,
            r#"{"error":"invalid_client"}"#,
            r#"{"error":"invalid_client"}"#,
        ),
        (503, "", "503 Service Unavailable"),
        // The decoding error would quote the token.
        (
            200,
            r#""the-token""#,
            "Unexpected token response: access_token is missing or not a string (HTTP 200)",
        ),
        (
            200,
            r#"{"access_token":"the-token","expires_in":"3600"}"#,
            "Unexpected token response: expires_in is missing or not a whole number (HTTP 200)",
        ),
    ] {
        let server = MockServer::start().await;
        Mock::given(path("/idp/connect/token"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .mount(&server)
            .await;
        let client = builder(&server).build().unwrap();
        let error = client.items().get_all(None).await.unwrap_err();
        assert!(matches!(error, Error::Auth { .. }), "{error:?}");
        assert_eq!(error.status().unwrap(), status);
        assert_eq!(error.operation(), None);
        assert_eq!(
            error.to_string(),
            format!("Authentication failed: {message}")
        );
        assert_no_credentials(&error, &error.to_string());
    }
}

#[tokio::test]
async fn a_token_request_without_an_answer_does_not_reveal_the_secret() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            read_request(&stream.unwrap());
        }
    });
    let client = KeezClient::builder("app-id", "client-eid", "s3cret", Environment::Staging)
        .base_url(url)
        .build()
        .unwrap();
    let error = client.items().get_all(None).await.unwrap_err();
    assert!(matches!(
        error,
        Error::Auth {
            status: None,
            source: Some(_),
            ..
        }
    ));
    assert_no_credentials(&error, &error.to_string());
    assert_no_credentials(&client, "");
}

#[tokio::test]
async fn api_errors_do_not_reveal_credentials() {
    let (_rejecting, rejected) = answering(ResponseTemplate::new(400)).await;
    let (_unreadable, undecodable) = answering(ResponseTemplate::new(200)).await;
    let clients = [
        rejected,
        undecodable,
        cut_off_client(""),
        cut_off_client("HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n{"),
    ];
    for client in clients {
        let error = client.items().get_all(None).await.unwrap_err();
        assert_no_credentials(&error, &error.to_string());
        assert_no_credentials(&client, "");
    }
}

/// Such a request is never sent, so this is not a network error.
#[tokio::test]
async fn a_token_that_cannot_be_sent_is_an_api_error_without_a_status() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": "the-token\n", "expires_in": 3600})),
        )
        .mount(&server)
        .await;
    let client = builder(&server).build().unwrap();
    let error = client.items().get_all(None).await.unwrap_err();
    let Error::Api(api_error) = &error else {
        panic!("{error:?}")
    };
    assert_eq!(api_error.operation, "items.get_all");
    assert_eq!(api_error.status, None);
    assert_eq!(
        api_error.message,
        "Failed to get all items: builder error: failed to parse header value"
    );
    assert_eq!(api_error.response_body, None);
    assert!(api_requests(&server).await.is_empty());
    assert_no_credentials(&error, &error.to_string());
}

/// Keez got the request, so it must not pass for one that was never sent.
#[tokio::test]
async fn a_redirect_that_cannot_be_followed_is_a_network_error() {
    let redirect = ResponseTemplate::new(302).insert_header("Location", "keezapp://login");
    let (server, client) = answering(redirect).await;
    let error = client.invoices().create(&invoice()).await.unwrap_err();
    assert!(matches!(error, Error::Network { .. }), "{error:?}");
    assert_eq!(api_requests(&server).await.len(), 1);
}

#[tokio::test]
async fn error_bodies_are_read_despite_encoding_problems() {
    for (body, message) in [
        (
            &b"\xef\xbb\xbf{\"Code\":\"400\",\"Message\":\"Seria nu exista\"}"[..],
            "Failed to create invoice: Seria nu exista",
        ),
        (
            &b"{\"Code\":\"400\",\"Message\":\"Seria nu exist\xe3\"}"[..],
            "Failed to create invoice: Seria nu exist\u{fffd}",
        ),
    ] {
        let (_server, client) = answering(ResponseTemplate::new(400).set_body_bytes(body)).await;
        let error = client.invoices().create(&invoice()).await.unwrap_err();
        assert_eq!(error.to_string(), message);
        let Error::Api(error) = error else {
            panic!("{error:?}")
        };
        assert_eq!(error.code.as_deref(), Some("400"));
    }
}
