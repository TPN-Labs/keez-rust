mod common;

use common::*;
use keez_invoicing::{Error, SendInvoiceEmailParams};
use serde_json::json;

fn params(to: &str, cc: &[&str], bcc: &[&str]) -> SendInvoiceEmailParams {
    let owned = |emails: &[&str]| emails.iter().map(|&email| email.to_owned()).collect();
    SendInvoiceEmailParams {
        to: to.into(),
        cc: owned(cc),
        bcc: owned(bcc),
    }
}

#[tokio::test]
async fn emails_an_invoice() {
    let full = SendInvoiceEmailParams {
        to: "a@example.com".into(),
        cc: vec!["b@example.com".into(), "c@example.com".into()],
        bcc: vec!["d@example.com".into()],
    };
    for (params, recipients) in [
        ("a@example.com".into(), json!({"to": "a@example.com"})),
        (
            full,
            json!({
                "to": "a@example.com",
                "cc": "b@example.com,c@example.com",
                "bcc": "d@example.com",
            }),
        ),
    ] {
        let (server, client) = setup().await;
        mock(&server, "POST", "/invoices/delivery", 200, json!({})).await;
        client.invoices().send_email(params, "inv").await.unwrap();
        assert_eq!(
            sent_body(&server).await,
            json!({
                "invoiceExternalId": "inv",
                "info": [{
                    "deliveryMethod": "Email",
                    "representationType": "Attachment",
                    "recipients": recipients,
                }],
            })
        );
    }
}

/// Keez reports success for such recipients, so nobody would notice.
#[tokio::test]
async fn rejects_invalid_recipients_without_a_request() {
    let to = "a@example.com";
    for (params, field) in [
        (params("", &[], &[]), "to"),
        (params("   ", &[], &[]), "to"),
        (params("client.example.com", &[], &[]), "to"),
        (params(to, &[""], &[]), "cc"),
        (params(to, &["b@example.com", "  "], &[]), "cc"),
        (params(to, &[], &["d.example.com"]), "bcc"),
        (
            params(to, &["b@example.com"], &["d@example.com", ""]),
            "bcc",
        ),
    ] {
        let (server, client) = setup().await;
        let error = client
            .invoices()
            .send_email(params.clone(), "inv")
            .await
            .unwrap_err();
        let message = format!("Invalid \"{field}\" recipient: expected an email address");
        assert_eq!(error.to_string(), message, "{params:?}");
        assert!(matches!(error, Error::Validation { .. }), "{error:?}");
        assert_eq!(error.problems(), [message]);
        assert!(server.received_requests().await.unwrap().is_empty());
    }
}
