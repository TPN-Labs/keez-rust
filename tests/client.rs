mod common;

use common::*;
use keez_invoicing::{Environment, Error, KeezClient};
use serde_json::json;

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
        assert!(matches!(result, Err(Error::Validation { .. })), "{url}");
    }
}

#[test]
fn debug_output_hides_the_secret() {
    let builder = KeezClient::builder("app", "eid", "s3cret", Environment::Live);
    assert!(!format!("{builder:?}").contains("s3cret"));
    assert!(!format!("{:?}", builder.build().unwrap()).contains("s3cret"));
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
        "Failed to get all invoices: Seria nu permite spatii"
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
async fn ids_cannot_change_the_request_path() {
    // Keez decodes `%2F` and resolves dot segments, and the `url` crate drops
    // tabs and line breaks, so none of these can be made safe by encoding them.
    for id in [
        "", "  ", ".", "..", "../x", "a/b", "a/", "..\\x", ".\t.", "a\nb", "a\r",
    ] {
        let (server, client) = setup().await;
        let error = client.items().get_by_id(id).await.unwrap_err();
        let message = format!("Invalid external ID: {id:?}");
        assert!(matches!(error, Error::Validation { .. }), "{id:?}");
        assert_eq!(error.to_string(), message);
        assert_eq!(error.problems(), [message]);
        assert!(server.received_requests().await.unwrap().is_empty());
    }
}

#[tokio::test]
async fn other_characters_in_ids_are_percent_encoded() {
    for (id, encoded) in [
        ("a?b#c", "a%3Fb%23c"),
        ("%2e%2e", "%252e%252e"),
        ("..%2Fx", "..%252Fx"),
    ] {
        let (server, _) = setup().await;
        let client = KeezClient::builder("app-id", id, "s3cret", Environment::Staging)
            .base_url(server.uri())
            .build()
            .unwrap();
        client.items().get_by_id(id).await.unwrap_err();
        assert_eq!(
            api_requests(&server).await[0].url.path(),
            format!("{API}/{encoded}/items/{encoded}")
        );
    }
}
