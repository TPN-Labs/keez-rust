mod common;

use std::io::Write;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use common::*;
use futures_util::future::join_all;
use keez_invoicing::{CreateItemRequest, Environment, Error, KeezClient};
use serde_json::{Value, json};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const TOKEN: &str = "/idp/connect/token";
const INVOICES: &str = "/client-eid/invoices";
const ITEMS: &str = "/client-eid/items";

async fn call(client: &KeezClient) -> Result<(), Error> {
    client.items().get_all(None).await.map(drop)
}

/// Answers the first `times` token requests with `response`.
async fn mock_token_answer(server: &MockServer, times: u64, response: ResponseTemplate) {
    Mock::given(path(TOKEN))
        .respond_with(response)
        .up_to_n_times(times)
        .mount(server)
        .await;
}

/// Hands out `token-1`, then `token-2` and so on.
async fn mock_numbered_tokens(server: &MockServer) {
    let issued = AtomicUsize::new(0);
    Mock::given(path(TOKEN))
        .respond_with(move |_: &Request| {
            let number = issued.fetch_add(1, Ordering::SeqCst) + 1;
            ResponseTemplate::new(200).set_body_json(
                json!({"access_token": format!("token-{number}"), "expires_in": 3600}),
            )
        })
        .mount(server)
        .await;
}

/// Accepts only API requests with the token `valid`. The answers to the others
/// arrive one after another, once all requests sent together have been received.
async fn mock_api_accepting(server: &MockServer, valid: &'static str) {
    let rejected = AtomicU64::new(0);
    Mock::given(path_regex(format!("^{API}/")))
        .respond_with(move |request: &Request| {
            if request.headers["authorization"] != format!("Bearer {valid}").as_str() {
                let delay = 200 + 20 * rejected.fetch_add(1, Ordering::SeqCst);
                return ResponseTemplate::new(401)
                    .set_body_json(json!({"Message": "Unauthorized"}))
                    .set_delay(Duration::from_millis(delay));
            }
            ResponseTemplate::new(200).set_body_json(match request.method.as_str() {
                "GET" => json!([]),
                _ => json!({"externalId": "new-id"}),
            })
        })
        .mount(server)
        .await;
}

/// Method and token of every API request received so far.
async fn sent(server: &MockServer) -> Vec<String> {
    let requests = api_requests(server).await;
    let token = |r: &Request| r.headers["authorization"].to_str().unwrap()[7..].to_owned();
    requests
        .iter()
        .map(|r| format!("{} {}", r.method, token(r)))
        .collect()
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
async fn the_token_request_is_retried_after_a_transient_failure() {
    for status in [429, 502, 503, 504] {
        let server = MockServer::start().await;
        mock_token_answer(&server, 1, ResponseTemplate::new(status)).await;
        mock_token(&server, 3600).await;
        mock(&server, "GET", ITEMS, 200, json!([])).await;
        let client = builder(&server)
            .retry_non_idempotent_requests(false)
            .build()
            .unwrap();

        call(&client).await.unwrap();

        let all = server.received_requests().await.unwrap();
        assert_eq!(token_requests(&server).await, 2, "{status}");
        assert_eq!(all[0].body, all[1].body, "{status}");
    }
}

#[tokio::test]
async fn the_token_request_is_retried_after_a_network_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let token_requests = Arc::new(AtomicUsize::new(0));
    let counter = token_requests.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let body = if !read_request(&stream).starts_with("POST /idp/") {
                "[]"
            } else if counter.fetch_add(1, Ordering::SeqCst) == 0 {
                continue; // Closes the connection without an answer
            } else {
                r#"{"access_token":"the-token","expires_in":3600}"#
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let client = KeezClient::builder("app-id", "client-eid", "s3cret", Environment::Staging)
        .base_url(url)
        .retry_base_delay(Duration::ZERO)
        .retry_non_idempotent_requests(false)
        .build()
        .unwrap();

    call(&client).await.unwrap();
    assert_eq!(token_requests.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn token_retries_stop_at_max_retries() {
    for retries in [0, 2] {
        let server = MockServer::start().await;
        mock_token_answer(&server, u64::MAX, ResponseTemplate::new(502)).await;
        let client = builder(&server).max_retries(retries).build().unwrap();

        let error = call(&client).await.unwrap_err();
        assert!(matches!(error, Error::Auth { .. }), "{error:?}");
        assert_eq!(error.status().unwrap(), 502);
        assert_eq!(token_requests(&server).await, retries as usize + 1);
    }
}

#[tokio::test]
async fn rejected_credentials_are_not_retried() {
    for status in [400, 401] {
        let server = MockServer::start().await;
        mock_token_answer(&server, u64::MAX, ResponseTemplate::new(status)).await;
        let client = builder(&server)
            .retry_non_idempotent_requests(true)
            .build()
            .unwrap();

        let error = call(&client).await.unwrap_err();
        assert!(matches!(error, Error::Auth { .. }), "{error:?}");
        assert_eq!(error.status().unwrap(), status);
        assert_eq!(token_requests(&server).await, 1);
    }
}

/// Otherwise each of them would wait for the retries of all the others first.
#[tokio::test]
async fn concurrent_calls_share_a_failed_token_refresh() {
    let server = MockServer::start().await;
    mock_token_answer(&server, 2, ResponseTemplate::new(503)).await;
    mock_token(&server, 3600).await;
    mock(&server, "GET", ITEMS, 200, json!([])).await;
    let client = builder(&server).max_retries(1).build().unwrap();

    for result in join_all((0..10).map(|_| call(&client))).await {
        let error = result.unwrap_err();
        assert!(matches!(error, Error::Auth { .. }), "{error:?}");
        assert_eq!(error.status().unwrap(), 503);
        assert_eq!(
            error.to_string(),
            "Authentication failed: 503 Service Unavailable"
        );
    }
    assert_eq!(token_requests(&server).await, 2);

    // A later call tries again.
    call(&client).await.unwrap();
    assert_eq!(token_requests(&server).await, 3);
}

/// They have no `source` that could tell what went wrong.
#[tokio::test]
async fn calls_that_share_a_failed_token_refresh_name_its_cause() {
    let server = MockServer::start().await;
    let response = ResponseTemplate::new(200).set_delay(Duration::from_secs(5));
    mock_token_answer(&server, u64::MAX, response).await;
    let client = builder(&server)
        .timeout(Some(Duration::from_millis(200)))
        .max_retries(0)
        .build()
        .unwrap();

    let mut shared = 0;
    for result in join_all((0..3).map(|_| call(&client))).await {
        match result.unwrap_err() {
            Error::Auth {
                source: Some(source),
                ..
            } => assert!(source.is_timeout()),
            Error::Auth { message, .. } => {
                assert!(message.contains("timed out"), "{message}");
                shared += 1;
            }
            error => panic!("{error:?}"),
        }
    }
    assert_eq!(shared, 2);
    assert_eq!(token_requests(&server).await, 1);
}

#[tokio::test]
async fn an_unusable_token_response_names_the_problem_without_the_body() {
    const NO_TOKEN: &str = "access_token is missing or not a string";
    const NO_EXPIRY: &str = "expires_in is missing or not a positive number";
    const NOT_BEARER: &str = "token_type is not Bearer";
    let body = |field: &str, value: Value| {
        let mut body =
            json!({"access_token": "secret-token", "expires_in": 3600, "token_type": "Bearer"});
        body[field] = value;
        body.to_string()
    };
    for (body, problem) in [
        ("<html>secret-token</html>".to_owned(), NO_TOKEN),
        (String::new(), NO_TOKEN),
        ("null".to_owned(), NO_TOKEN),
        (body("access_token", Value::Null), NO_TOKEN),
        (body("access_token", json!("")), NO_TOKEN),
        (body("access_token", json!(42)), NO_TOKEN),
        (r#"{"access_token":"secret-token"}"#.to_owned(), NO_EXPIRY),
        (body("expires_in", Value::Null), NO_EXPIRY),
        (body("expires_in", json!("3600")), NO_EXPIRY),
        (body("expires_in", json!(0)), NO_EXPIRY),
        (body("expires_in", json!(-1)), NO_EXPIRY),
        (body("token_type", json!("DPoP")), NOT_BEARER),
        (body("token_type", json!(42)), NOT_BEARER),
    ] {
        let server = MockServer::start().await;
        mock_token_answer(
            &server,
            u64::MAX,
            ResponseTemplate::new(200).set_body_string(&body),
        )
        .await;
        let client = builder(&server).build().unwrap();

        let error = call(&client).await.unwrap_err();
        let Error::Auth {
            message, status, ..
        } = &error
        else {
            panic!("{body}: {error:?}")
        };
        let expected = format!("Unexpected token response: {problem} (HTTP 200)");
        assert_eq!(*message, expected, "{body}");
        assert_eq!(status.unwrap(), 200);
        assert!(!format!("{error} {error:?}").contains("secret-token"));
        assert_eq!(token_requests(&server).await, 1, "{body}");
        assert!(api_requests(&server).await.is_empty());
    }
}

#[tokio::test]
async fn the_token_type_is_optional_and_in_any_letter_case() {
    for token_type in [json!("bearer"), json!("BEARER"), Value::Null] {
        let server = MockServer::start().await;
        let body = json!({"access_token": "t", "expires_in": 3600, "token_type": token_type});
        mock_token_answer(&server, 1, ResponseTemplate::new(200).set_body_json(body)).await;
        mock(&server, "GET", ITEMS, 200, json!([])).await;
        call(&builder(&server).build().unwrap()).await.unwrap();
        assert_eq!(sent(&server).await, ["GET t"]);
    }
}

#[tokio::test]
async fn a_short_lived_token_is_reused() {
    let server = MockServer::start().await;
    mock_token(&server, 60).await;
    mock(&server, "GET", ITEMS, 200, json!([])).await;
    let client = builder(&server).build().unwrap();

    call(&client).await.unwrap();
    call(&client).await.unwrap();
    assert_eq!(token_requests(&server).await, 1);
}

#[tokio::test]
async fn the_lifetime_starts_when_the_token_is_requested() {
    let server = MockServer::start().await;
    // Refreshed after 0.9 s, so it is outdated by the time it arrives.
    let response = ResponseTemplate::new(200)
        .set_body_json(json!({"access_token": "t", "expires_in": 1.0}))
        .set_delay(Duration::from_secs(1));
    mock_token_answer(&server, u64::MAX, response).await;
    mock(&server, "GET", ITEMS, 200, json!([])).await;
    let client = builder(&server).build().unwrap();

    call(&client).await.unwrap();
    call(&client).await.unwrap();
    assert_eq!(token_requests(&server).await, 2);
}

/// Otherwise each of them would send its own token request after the previous one.
#[tokio::test]
async fn concurrent_calls_share_a_token_that_is_outdated_when_it_arrives() {
    let server = MockServer::start().await;
    let response = ResponseTemplate::new(200)
        .set_body_json(json!({"access_token": "t", "expires_in": 0.1}))
        .set_delay(Duration::from_millis(300));
    mock_token_answer(&server, u64::MAX, response).await;
    mock(&server, "GET", ITEMS, 200, json!([])).await;
    let client = builder(&server).build().unwrap();

    for result in join_all((0..5).map(|_| call(&client))).await {
        result.unwrap();
    }
    assert_eq!(token_requests(&server).await, 1);
}

#[tokio::test]
async fn a_rejected_token_is_replaced_and_the_request_repeated_once() {
    for verb in ["GET", "POST"] {
        let server = MockServer::start().await;
        mock_numbered_tokens(&server).await;
        mock_api_accepting(&server, "token-2").await;
        let client = builder(&server).max_retries(0).build().unwrap();

        if verb == "GET" {
            call(&client).await.unwrap();
        } else {
            let item = CreateItemRequest::default();
            assert_eq!(client.items().create(&item).await.unwrap(), "new-id");
        }
        let expected = ["token-1", "token-2"].map(|token| format!("{verb} {token}"));
        assert_eq!(sent(&server).await, expected);
        assert_eq!(token_requests(&server).await, 2);

        // The new token is kept.
        call(&client).await.unwrap();
        assert_eq!(sent(&server).await[2..], ["GET token-2"]);
        assert_eq!(token_requests(&server).await, 2);
    }
}

#[tokio::test]
async fn a_second_401_is_returned() {
    let server = MockServer::start().await;
    mock_numbered_tokens(&server).await;
    mock_api_accepting(&server, "none").await;
    let client = builder(&server).build().unwrap();

    let error = call(&client).await.unwrap_err();
    assert!(matches!(error, Error::Api(_)), "{error:?}");
    assert_eq!(error.status().unwrap(), 401);
    assert_eq!(sent(&server).await, ["GET token-1", "GET token-2"]);
}

/// The status is enough to know that the request was not processed.
#[tokio::test]
async fn a_401_counts_even_if_the_rest_of_the_answer_is_lost() {
    for verb in ["GET", "POST"] {
        let (url, requests) =
            counting_cut_off_server("HTTP/1.1 401 No\r\nContent-Length: 9\r\n\r\n{");
        let client = KeezClient::builder("app-id", "client-eid", "s3cret", Environment::Staging)
            .base_url(url)
            .retry_base_delay(Duration::ZERO)
            .build()
            .unwrap();
        let item = CreateItemRequest::default();
        let result = match verb {
            "GET" => call(&client).await,
            _ => client.items().create(&item).await.map(drop),
        };
        assert_eq!(result.unwrap_err().status().unwrap(), 401);
        assert_eq!(requests.load(Ordering::SeqCst), 2, "{verb}");
    }
}

#[tokio::test]
async fn a_401_without_a_new_token_is_an_authentication_error() {
    let server = MockServer::start().await;
    let token = json!({"access_token": "token-1", "expires_in": 3600});
    mock_token_answer(&server, 1, ResponseTemplate::new(200).set_body_json(token)).await;
    mock_token_answer(&server, u64::MAX, ResponseTemplate::new(400)).await;
    mock_api_accepting(&server, "none").await;
    let client = builder(&server).build().unwrap();

    let error = call(&client).await.unwrap_err();
    assert!(matches!(error, Error::Auth { .. }), "{error:?}");
    assert_eq!(error.status().unwrap(), 400);
    assert_eq!(sent(&server).await, ["GET token-1"]);
}

#[tokio::test]
async fn other_errors_do_not_replace_the_token() {
    let (server, client) = setup().await;
    mock(&server, "GET", ITEMS, 403, json!({"Message": "Forbidden"})).await;

    assert_eq!(call(&client).await.unwrap_err().status().unwrap(), 403);
    assert_eq!(api_requests(&server).await.len(), 1);
    assert_eq!(token_requests(&server).await, 1);
}

/// Most of the 401s arrive when the token has already been replaced.
#[tokio::test]
async fn concurrent_calls_with_a_rejected_token_share_one_new_token() {
    let server = MockServer::start().await;
    mock_numbered_tokens(&server).await;
    mock_api_accepting(&server, "token-2").await;
    let client = builder(&server).build().unwrap();

    for result in join_all((0..10).map(|_| call(&client))).await {
        result.unwrap();
    }
    let sent = sent(&server).await;
    let count = |request: &str| sent.iter().filter(|sent| *sent == request).count();
    assert_eq!((count("GET token-1"), count("GET token-2")), (10, 10));
    assert_eq!(token_requests(&server).await, 2);
}
