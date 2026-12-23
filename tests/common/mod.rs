#![allow(dead_code)] // Each test binary uses a different subset.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use keez_invoicing::{
    Environment, Error, InvoiceLineItem, InvoiceRequestV2, KeezClient, KeezClientBuilder, Partner,
    PaymentType,
};
use rust_decimal::dec;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub const API: &str = "/api/v1.0/public-api";
/// Relative to [`API`].
pub const INVOICES: &str = "/client-eid/invoices";

pub fn builder(server: &MockServer) -> KeezClientBuilder {
    KeezClient::builder("app-id", "client-eid", "s3cret", Environment::Staging)
        .base_url(server.uri())
        .retry_base_delay(Duration::from_millis(1))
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

pub fn partner() -> Partner {
    Partner {
        is_legal_person: true,
        partner_name: "DIGITAL KEEZ SRL".into(),
        identification_number: Some("37888790".into()),
        country_code: Some("RO".into()),
        ..Default::default()
    }
}

/// One piece of 100 RON plus 21% VAT.
pub fn line() -> InvoiceLineItem {
    InvoiceLineItem {
        item_external_id: "item".into(),
        quantity: dec!(1),
        unit_price: dec!(100),
        vat_percent: dec!(21),
        original_net_amount: dec!(100),
        original_vat_amount: dec!(21),
        net_amount: dec!(100),
        vat_amount: dec!(21),
        gross_amount: dec!(121),
        ..Default::default()
    }
}

/// An invoice that is valid if its lines are.
pub fn invoice(items: Vec<InvoiceLineItem>) -> InvoiceRequestV2 {
    InvoiceRequestV2::new(
        "SERIE",
        20260328,
        20260328,
        "RON",
        PaymentType::BankTransfer,
        partner(),
        items,
    )
}

/// The body that both `create` and `update` send for `request`.
pub async fn sent(request: &InvoiceRequestV2) -> Value {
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

/// Asserts that `create` and `update` report exactly `expected`, without sending anything.
pub async fn assert_problems(request: &InvoiceRequestV2, expected: &[&str]) {
    let (server, client) = setup().await;
    let invoices = client.invoices();
    for error in [
        invoices.create(request).await.unwrap_err(),
        invoices.update("inv", request).await.unwrap_err(),
    ] {
        assert!(matches!(error, Error::Validation { .. }), "{error:?}");
        assert_eq!(error.problems(), expected);
        assert_eq!(
            error.to_string(),
            format!("Invalid invoice: {}", expected.join("; "))
        );
    }
    // Not even for a token.
    assert!(server.received_requests().await.unwrap().is_empty());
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

/// Starts a server that hands out tokens, answers every other request with
/// `response` as is, and then closes the connection. Returns its base URL.
///
/// `response` can be cut short, or empty for no answer at all.
pub fn cut_off_server(response: &'static str) -> String {
    counting_cut_off_server(response).0
}

/// Like [`cut_off_server`], and also counts the requests other than for tokens.
pub fn counting_cut_off_server(response: &'static str) -> (String, Arc<AtomicUsize>) {
    let requests = Arc::new(AtomicUsize::new(0));
    let counter = requests.clone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            if read_request(&stream).starts_with("POST /idp/") {
                let body = r#"{"access_token":"the-token","expires_in":3600}"#;
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            } else {
                counter.fetch_add(1, Ordering::SeqCst);
                stream.write_all(response.as_bytes()).unwrap();
            }
        }
    });
    (url, requests)
}

/// Reads a whole request, since closing a connection with unread data can
/// discard the answer, and returns its first line.
pub fn read_request(stream: &TcpStream) -> String {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).unwrap();
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim().to_ascii_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
    }
    reader.read_exact(&mut vec![0; length]).unwrap();
    request_line
}
