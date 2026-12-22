mod common;

use common::*;
use keez_invoicing::{CreateItemRequest, Environment, Error, KeezClient, PatchItemRequest};
use serde_json::json;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

const INVOICES: &str = "/client-eid/invoices";

#[test]
fn environments_have_the_documented_urls() {
    assert_eq!(Environment::Live.base_url(), "https://app.keez.ro");
    assert_eq!(Environment::Staging.base_url(), "https://staging.keez.ro");
}

#[test]
fn rejects_an_invalid_base_url() {
    for url in ["not a url", "mailto:a@b.c"] {
        let result = KeezClient::builder("a", "b", "c", Environment::Live)
            .base_url(url)
            .build();
        assert!(matches!(result, Err(Error::Config(_))), "{url}");
    }
}

#[test]
fn debug_output_hides_the_secret() {
    let builder = KeezClient::builder("app", "eid", "s3cret", Environment::Live);
    assert!(!format!("{builder:?}").contains("s3cret"));
    assert!(!format!("{:?}", builder.build().unwrap()).contains("s3cret"));
}

#[tokio::test]
async fn authenticates_and_reuses_the_token() {
    let (server, client) = setup().await;
    mock(&server, "GET", INVOICES, 200, json!([])).await;

    client.invoices().get_all(None).await.unwrap();
    client.clone().invoices().get_all(None).await.unwrap();

    assert_eq!(token_requests(&server).await, 1);
    let all = server.received_requests().await.unwrap();
    assert_eq!(
        String::from_utf8_lossy(&all[0].body),
        "client_id=appapp-id&client_secret=s3cret&grant_type=client_credentials&scope=public-api"
    );
    for request in api_requests(&server).await {
        assert_eq!(request.headers["authorization"], "Bearer the-token");
    }
}

#[tokio::test]
async fn concurrent_calls_share_one_token_refresh() {
    let (server, client) = setup().await;
    mock(&server, "GET", INVOICES, 200, json!([])).await;

    let invoices = client.invoices();
    let (a, b, c) = tokio::join!(
        invoices.get_all(None),
        invoices.get_all(None),
        invoices.get_all(None)
    );
    assert!(a.is_ok() && b.is_ok() && c.is_ok());
    assert_eq!(token_requests(&server).await, 1);
}

#[tokio::test]
async fn refreshes_a_token_within_five_minutes_of_expiry() {
    let server = MockServer::start().await;
    mock_token(&server, 299).await;
    mock(&server, "GET", INVOICES, 200, json!([])).await;
    let client = builder(&server).build().unwrap();

    client.invoices().get_all(None).await.unwrap();
    client.invoices().get_all(None).await.unwrap();

    assert_eq!(token_requests(&server).await, 2);
}

#[tokio::test]
async fn reports_authentication_failures() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_client"})))
        .mount(&server)
        .await;
    let client = builder(&server).build().unwrap();

    let error = client.invoices().get_all(None).await.unwrap_err();
    assert!(matches!(error, Error::Auth { .. }));
    assert_eq!(error.status().unwrap(), 400);
    assert!(error.to_string().contains("invalid_client"));
    assert!(api_requests(&server).await.is_empty());
}

#[tokio::test]
async fn api_errors_carry_the_keez_message() {
    let (server, client) = setup().await;
    let body = json!({"Code": "400", "Message": "Seria nu permite spatii", "Id": "x"});
    mock(&server, "GET", INVOICES, 400, body).await;

    let error = client.invoices().get_all(None).await.unwrap_err();
    assert_eq!(error.status().unwrap(), 400);
    assert_eq!(
        error.to_string(),
        "failed to get all invoices: Seria nu permite spatii"
    );
    assert_eq!(api_requests(&server).await.len(), 1);
}

#[tokio::test]
async fn undecodable_responses_name_the_problem() {
    let (server, client) = setup().await;
    mock(
        &server,
        "GET",
        "/client-eid/items",
        200,
        json!([{"externalId": "x"}]),
    )
    .await;

    let error = client.items().get_all(None).await.unwrap_err();
    assert!(matches!(error, Error::Decode { .. }));
    assert!(
        error.to_string().contains("missing field `name`"),
        "{error}"
    );
}

#[tokio::test]
async fn recovers_from_a_transient_failure() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    mock(&server, "GET", INVOICES, 200, json!([])).await;

    client.invoices().get_all(None).await.unwrap();
    assert_eq!(api_requests(&server).await.len(), 3);
}

#[tokio::test]
async fn idempotent_requests_are_retried_three_times_by_default() {
    for status in [429, 500, 502, 503, 504] {
        let (server, client) = setup().await;
        mock(&server, "DELETE", INVOICES, status, json!({})).await;
        let error = client.invoices().delete("id").await.unwrap_err();
        assert_eq!(error.status().unwrap(), status);
        assert_eq!(api_requests(&server).await.len(), 4, "{status}");
    }
}

#[tokio::test]
async fn retries_can_be_disabled() {
    let (server, _) = setup().await;
    mock(&server, "GET", INVOICES, 503, json!({})).await;
    let client = builder(&server).max_retries(0).build().unwrap();
    client.invoices().get_all(None).await.unwrap_err();
    assert_eq!(api_requests(&server).await.len(), 1);
}

#[tokio::test]
async fn post_and_patch_are_retried_only_when_rate_limited() {
    for (status, expected) in [(429, 4), (500, 1), (503, 1)] {
        let (server, client) = setup().await;
        mock(&server, "POST", "/client-eid/items", status, json!({})).await;
        let item = CreateItemRequest::default();
        client.items().create(&item).await.unwrap_err();
        assert_eq!(api_requests(&server).await.len(), expected, "POST {status}");

        let (server, client) = setup().await;
        mock(&server, "PATCH", "/client-eid/items/i", status, json!({})).await;
        let patch = PatchItemRequest::default();
        client.items().patch("i", &patch).await.unwrap_err();
        assert_eq!(
            api_requests(&server).await.len(),
            expected,
            "PATCH {status}"
        );
    }
}

#[tokio::test]
async fn post_retries_can_be_enabled() {
    let (server, _) = setup().await;
    mock(
        &server,
        "POST",
        "/client-eid/invoices/valid",
        503,
        json!({}),
    )
    .await;
    let client = builder(&server)
        .retry_non_idempotent_requests(true)
        .build()
        .unwrap();
    client.invoices().validate("id").await.unwrap_err();
    assert_eq!(api_requests(&server).await.len(), 4);
}

#[tokio::test]
async fn ids_cannot_change_the_request_path() {
    let (server, client) = setup().await;
    client.items().get_by_id("a/b?c#d").await.unwrap_err();
    let requests = api_requests(&server).await;
    assert_eq!(
        requests[0].url.path(),
        format!("{API}/client-eid/items/a%2Fb%3Fc%23d")
    );
}
