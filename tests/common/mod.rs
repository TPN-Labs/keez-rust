#![allow(dead_code)] // Each test binary uses a different subset.

use std::time::Duration;

use keez_invoicing::{Environment, KeezClient, KeezClientBuilder};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub const API: &str = "/api/v1.0/public-api";

pub fn builder(server: &MockServer) -> KeezClientBuilder {
    KeezClient::builder("app-id", "client-eid", "s3cret", Environment::Staging)
        .base_url(server.uri())
        .retry_delay(Duration::from_millis(1))
}

pub async fn mock_token(server: &MockServer, expires_in: u64) {
    Mock::given(method("POST"))
        .and(path("/idp/connect/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "the-token",
            "expires_in": expires_in,
            "token_type": "Bearer",
        })))
        .mount(server)
        .await;
}

/// A server that hands out tokens, and a client for it.
pub async fn setup() -> (MockServer, KeezClient) {
    let server = MockServer::start().await;
    mock_token(&server, 3600).await;
    let client = builder(&server).build().unwrap();
    (server, client)
}

/// Answers `verb` requests to `route` (relative to the API root).
pub async fn mock(server: &MockServer, verb: &str, route: &str, status: u16, body: Value) {
    Mock::given(method(verb))
        .and(path(format!("{API}{route}")))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(server)
        .await;
}

/// API requests received so far, without the token ones.
pub async fn api_requests(server: &MockServer) -> Vec<wiremock::Request> {
    let mut requests = server.received_requests().await.unwrap();
    requests.retain(|r| r.url.path().starts_with(API));
    requests
}

pub async fn token_requests(server: &MockServer) -> usize {
    let requests = server.received_requests().await.unwrap();
    requests.len() - api_requests(server).await.len()
}

/// JSON body of the only API request received.
pub async fn sent_body(server: &MockServer) -> Value {
    let requests = api_requests(server).await;
    assert_eq!(requests.len(), 1);
    requests[0].body_json().unwrap()
}

/// Query parameters of the only API request received.
pub async fn sent_query(server: &MockServer) -> Vec<(String, String)> {
    let requests = api_requests(server).await;
    assert_eq!(requests.len(), 1);
    requests[0].url.query_pairs().into_owned().collect()
}
