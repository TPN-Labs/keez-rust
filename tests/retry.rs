mod common;

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use common::*;
use keez_invoicing::{CreateItemRequest, Environment, Error, KeezClient, PatchItemRequest};
use serde_json::json;
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ITEMS: &str = "/client-eid/items";
const PAST_DATE: &str = "Wed, 31 Dec 2025 23:59:00 GMT";

/// Answers every API request with `response`, except the one that reads an item before it is
/// patched.
async fn answer(server: &MockServer, response: ResponseTemplate) {
    let item = json!({"externalId": "i", "name": "n"});
    Mock::given(method("GET"))
        .and(path(format!("{API}{ITEMS}/i")))
        .respond_with(ResponseTemplate::new(200).set_body_json(item))
        .with_priority(1)
        .mount(server)
        .await;
    Mock::given(path_regex(format!("^{API}/")))
        .respond_with(response)
        .mount(server)
        .await;
}

/// Sends a request that the crate makes with `verb`.
async fn call(client: &KeezClient, verb: &str) -> Result<(), Error> {
    let (items, item) = (client.items(), CreateItemRequest::default());
    let patch = PatchItemRequest {
        is_active: Some(false),
        ..Default::default()
    };
    match verb {
        "GET" => items.get_all(None).await.map(drop),
        "PUT" => items.create_with_id("i", &item).await.map(drop),
        "DELETE" => client.invoices().delete("i").await,
        "POST" => items.create(&item).await.map(drop),
        "PATCH" => items.patch("i", &patch).await,
        _ => panic!("no request uses {verb}"),
    }
}

/// How often a `verb` request is sent when Keez always answers `status`.
async fn attempts(client: &KeezClient, server: &MockServer, verb: &str, status: u16) -> usize {
    let sent = async || {
        let mut requests = api_requests(server).await;
        requests.retain(|request| request.method.as_str() == verb);
        requests.len()
    };
    let before = sent().await;
    let error = call(client, verb).await.unwrap_err();
    assert_eq!(error.status().unwrap(), status);
    sent().await - before
}

/// How often a `verb` request is sent to a server that sends only part of an answer.
async fn cut_off_attempts(response: &'static str, verb: &str) -> usize {
    let (url, requests) = counting_cut_off_server(response);
    let client = KeezClient::builder("app-id", "client-eid", "s3cret", Environment::Staging)
        .base_url(url)
        .retry_base_delay(Duration::ZERO)
        .build()
        .unwrap();
    let error = call(&client, verb).await.unwrap_err();
    assert!(matches!(error, Error::Network { .. }), "{error:?}");
    requests.load(Ordering::SeqCst)
}

#[tokio::test]
async fn recovers_from_a_transient_failure() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    mock(&server, "GET", ITEMS, 200, json!([])).await;

    client.items().get_all(None).await.unwrap();
    assert_eq!(api_requests(&server).await.len(), 3);
}

#[tokio::test]
async fn http_500_is_never_retried() {
    let (server, _) = setup().await;
    answer(&server, ResponseTemplate::new(500)).await;
    for enabled in [false, true] {
        let client = builder(&server)
            .retry_non_idempotent_requests(enabled)
            .build()
            .unwrap();
        for verb in ["GET", "PUT", "DELETE", "POST", "PATCH"] {
            assert_eq!(attempts(&client, &server, verb, 500).await, 1, "{verb}");
        }
    }
}

#[tokio::test]
async fn idempotent_requests_are_retried_three_times_by_default() {
    for status in [429, 502, 503, 504] {
        let (server, client) = setup().await;
        answer(&server, ResponseTemplate::new(status)).await;
        for verb in ["GET", "PUT", "DELETE"] {
            let attempts = attempts(&client, &server, verb, status).await;
            assert_eq!(attempts, 4, "{verb} {status}");
        }
    }
}

#[tokio::test]
async fn post_and_patch_are_retried_only_when_rate_limited() {
    for (status, expected) in [(429, 4), (502, 1), (503, 1), (504, 1)] {
        let (server, client) = setup().await;
        answer(&server, ResponseTemplate::new(status)).await;
        for verb in ["POST", "PATCH"] {
            let attempts = attempts(&client, &server, verb, status).await;
            assert_eq!(attempts, expected, "{verb} {status}");
        }
    }
}

#[tokio::test]
async fn post_and_patch_retries_can_be_enabled() {
    let (server, _) = setup().await;
    answer(&server, ResponseTemplate::new(502)).await;
    let client = builder(&server)
        .retry_non_idempotent_requests(true)
        .build()
        .unwrap();
    for verb in ["POST", "PATCH"] {
        assert_eq!(attempts(&client, &server, verb, 502).await, 4, "{verb}");
    }
}

#[tokio::test]
async fn the_number_of_retries_can_be_changed() {
    let (server, _) = setup().await;
    answer(&server, ResponseTemplate::new(503)).await;
    for retries in [0, 1] {
        let client = builder(&server).max_retries(retries).build().unwrap();
        let attempts = attempts(&client, &server, "GET", 503).await;
        assert_eq!(attempts, retries as usize + 1);
    }
}

#[tokio::test]
async fn other_statuses_are_not_retried() {
    for status in [400, 404, 501] {
        let (server, client) = setup().await;
        answer(&server, ResponseTemplate::new(status)).await;
        assert_eq!(attempts(&client, &server, "GET", status).await, 1);
    }
}

#[tokio::test]
async fn network_errors_are_retried_unless_keez_may_apply_the_request_twice() {
    for (verb, attempts) in [("GET", 4), ("PUT", 4), ("DELETE", 4), ("POST", 1)] {
        assert_eq!(cut_off_attempts("", verb).await, attempts, "{verb}");
    }
}

#[tokio::test]
async fn a_status_counts_even_if_the_rest_of_the_answer_is_lost() {
    for (response, verb, attempts) in [
        ("HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n[", "GET", 4),
        ("HTTP/1.1 500 Error\r\nContent-Length: 9\r\n\r\n{", "GET", 1),
        ("HTTP/1.1 429 Slow\r\nContent-Length: 9\r\n\r\n{", "POST", 4),
        ("HTTP/1.1 503 Busy\r\nContent-Length: 9\r\n\r\n{", "POST", 1),
    ] {
        let sent = cut_off_attempts(response, verb).await;
        assert_eq!(sent, attempts, "{verb} {response}");
    }
}

#[tokio::test]
async fn waits_as_long_as_retry_after_asks() {
    let (server, _) = setup().await;
    let response = ResponseTemplate::new(429).insert_header("Retry-After", "1");
    answer(&server, response).await;
    let client = builder(&server).max_retries(1).build().unwrap();

    let start = Instant::now();
    assert_eq!(attempts(&client, &server, "GET", 429).await, 2);
    assert!(start.elapsed() >= Duration::from_secs(1));
}

#[tokio::test]
async fn retry_max_delay_limits_retry_after() {
    let (server, _) = setup().await;
    let response = ResponseTemplate::new(503).insert_header("Retry-After", "3600");
    answer(&server, response).await;
    let client = builder(&server)
        .retry_max_delay(Duration::from_millis(100))
        .max_retries(1)
        .build()
        .unwrap();

    let start = Instant::now();
    assert_eq!(attempts(&client, &server, "GET", 503).await, 2);
    // The random part takes off at most the base delay of 1 ms
    assert!(start.elapsed() >= Duration::from_millis(99));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn a_retry_after_that_does_not_apply_adds_no_delay() {
    for (status, retry_after) in [(429, "0"), (503, PAST_DATE), (429, "soon"), (502, "3600")] {
        let (server, client) = setup().await;
        let response = ResponseTemplate::new(status).insert_header("Retry-After", retry_after);
        answer(&server, response).await;

        let start = Instant::now();
        assert_eq!(attempts(&client, &server, "GET", status).await, 4);
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{status} {retry_after}"
        );
    }
}

#[tokio::test]
async fn a_timeout_is_a_network_error_and_applies_to_each_attempt() {
    let (server, _) = setup().await;
    let response = ResponseTemplate::new(200).set_delay(Duration::from_secs(5));
    answer(&server, response).await;
    let client = builder(&server)
        .timeout(Some(Duration::from_millis(200)))
        .max_retries(1)
        .build()
        .unwrap();

    match call(&client, "GET").await {
        Err(Error::Network { status, source, .. }) => {
            assert_eq!(status, None);
            assert!(source.is_timeout());
        }
        result => panic!("{result:?}"),
    }
    assert_eq!(api_requests(&server).await.len(), 2);
}

#[tokio::test]
async fn the_timeout_applies_to_the_token_request() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(5)))
        .mount(&server)
        .await;
    let client = builder(&server)
        .timeout(Some(Duration::from_millis(100)))
        .build()
        .unwrap();
    match call(&client, "GET").await {
        Err(Error::Auth { source, .. }) => assert!(source.unwrap().is_timeout()),
        result => panic!("{result:?}"),
    }
}

#[tokio::test]
async fn a_client_without_a_timeout_waits_for_the_answer() {
    let (server, _) = setup().await;
    let response = ResponseTemplate::new(200)
        .set_body_json(json!([]))
        .set_delay(Duration::from_millis(300));
    answer(&server, response).await;
    let client = builder(&server).timeout(None).build().unwrap();
    call(&client, "GET").await.unwrap();
}

#[tokio::test]
async fn pdf_downloads_get_more_time_than_a_short_timeout() {
    let (server, _) = setup().await;
    let response = ResponseTemplate::new(200)
        .set_body_string("%PDF-1.7")
        .set_delay(Duration::from_millis(600));
    answer(&server, response).await;
    let client = builder(&server)
        .timeout(Some(Duration::from_millis(200)))
        .build()
        .unwrap();
    let pdf = client.invoices().download_pdf("i").await.unwrap();
    assert_eq!(pdf, b"%PDF-1.7");
}
