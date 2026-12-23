mod common;

use common::*;
use keez_invoicing::{Error, InvoicePdfFile, KeezClient};
use reqwest::header::HeaderValue;
use serde_json::json;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

const ROUTE: &str = "/client-eid/invoices/inv/pdf";
const PDF: &[u8] = b"%PDF-1.7\n\xff\xfe\x00 binary";

/// A client whose PDF download is answered with `response`.
async fn answering(response: ResponseTemplate) -> (MockServer, KeezClient) {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .respond_with(response)
        .mount(&server)
        .await;
    (server, client)
}

async fn download(response: ResponseTemplate) -> Result<InvoicePdfFile, Error> {
    let (_server, client) = answering(response).await;
    client.invoices().download_pdf_file("inv").await
}

fn ok(body: impl Into<Vec<u8>>, content_type: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body, content_type)
}

/// The file name read from a `Content-Disposition` header.
async fn file_name(header: &[u8]) -> Option<String> {
    let header = HeaderValue::from_bytes(header).unwrap();
    let response = ok(PDF, "application/pdf").insert_header("Content-Disposition", header);
    download(response).await.unwrap().file_name
}

#[tokio::test]
async fn downloads_a_pdf() {
    let (server, client) = answering(ResponseTemplate::new(200).set_body_bytes(PDF)).await;
    assert_eq!(client.invoices().download_pdf("inv").await.unwrap(), PDF);
    assert_eq!(
        api_requests(&server).await[0].url.path(),
        format!("{API}{ROUTE}")
    );
}

#[tokio::test]
async fn downloads_a_pdf_with_its_name_and_content_type() {
    let response = ok(PDF, "Application/PDF; charset=binary").insert_header(
        "Content-Disposition",
        r#"attachment; filename="Factura INV 12.pdf""#,
    );
    let (server, client) = answering(response).await;
    let file = client.invoices().download_pdf_file("inv").await.unwrap();
    assert_eq!(file.file_name.as_deref(), Some("Factura INV 12.pdf"));
    assert_eq!(
        file.content_type.as_deref(),
        Some("Application/PDF; charset=binary")
    );
    assert_eq!(file.data, PDF);
    assert_eq!(
        api_requests(&server).await[0].url.path(),
        format!("{API}{ROUTE}")
    );
}

#[tokio::test]
async fn leaves_out_what_keez_did_not_send() {
    let file = download(ResponseTemplate::new(200).set_body_bytes(PDF))
        .await
        .unwrap();
    assert_eq!(file.file_name, None);
    assert_eq!(file.content_type, None);
    assert_eq!(file.data, PDF);
}

#[tokio::test]
async fn accepts_a_body_with_either_sign_of_a_pdf() {
    let after = |junk: usize| [&vec![b' '; junk], PDF].concat();
    for (body, content_type) in [
        (PDF.to_vec(), "application/octet-stream"),
        (after(100), "application/octet-stream"),
        // The marker ends at byte 1024.
        (after(1019), "application/octet-stream"),
        (b"no marker".to_vec(), "application/pdf"),
        (b"no marker".to_vec(), "Application/PDF ; charset=binary"),
    ] {
        let file = download(ok(body.clone(), content_type)).await.unwrap();
        assert_eq!(file.data, body, "{content_type}");
    }
}

#[tokio::test]
async fn rejects_a_body_without_a_sign_of_a_pdf() {
    let page = "<h1>Mentenanță</h1>";
    let exact = "ă".repeat(200);
    let long = "ă".repeat(201);
    let late_marker = format!("{}%PDF-1.7", " ".repeat(2000));
    for (body, content_type, shown) in [
        (page, "text/html", page.to_owned()),
        ("%PDF", "application/pdfx", "%PDF".into()),
        ("", "text/html", "(empty body)".into()),
        ("", "application/pdf", "(empty body)".into()),
        (&exact, "text/plain", exact.clone()),
        (&long, "text/plain", format!("{exact}...")),
        (
            &late_marker,
            "application/octet-stream",
            format!("{}...", " ".repeat(200)),
        ),
    ] {
        let (_server, client) = answering(ok(body, content_type)).await;
        let invoices = client.invoices();
        for error in [
            invoices.download_pdf("inv").await.unwrap_err(),
            invoices.download_pdf_file("inv").await.unwrap_err(),
        ] {
            assert_eq!(
                error.to_string(),
                format!(
                    "Failed to download invoice PDF: \
                     Keez returned a body that is not a PDF (HTTP 200): {shown}"
                )
            );
            assert!(matches!(error, Error::Api(_)), "{error:?}");
            assert_eq!(error.operation(), Some("invoices.download_pdf"));
            assert_eq!(error.status().unwrap(), 200);
        }
    }
}

#[tokio::test]
async fn an_error_answer_is_decoded_even_if_it_is_labelled_as_a_pdf() {
    let body = json!({"Code": "404", "Message": "Factura nu exista"}).to_string();
    let response = ResponseTemplate::new(404).set_body_raw(body, "application/pdf");
    let error = download(response).await.unwrap_err();
    assert_eq!(
        error.to_string(),
        "Failed to download invoice PDF: Factura nu exista"
    );
    let Error::Api(error) = error else {
        panic!("{error:?}")
    };
    assert_eq!(error.operation, "invoices.download_pdf");
    assert_eq!(error.status.unwrap(), 404);
    assert_eq!(error.code.as_deref(), Some("404"));
}

#[tokio::test]
async fn reads_the_file_name() {
    for (header, expected) in [
        ("attachment; filename=factura.pdf", "factura.pdf"),
        ("attachment; filename=INV_12.pdf; size=3", "INV_12.pdf"),
        (r#"Attachment;FileName = "a.pdf""#, "a.pdf"),
        // Separators and escapes in quotes.
        (r#"attachment; filename="a;b=\"c\".pdf""#, "a;b=_c_.pdf"),
        (
            r#"attachment; name="x; filename=no.pdf"; filename=a.pdf"#,
            "a.pdf",
        ),
        (r#"attachment; filename="a.pdf; size=3"#, "a.pdf"),
        // Sent as plain UTF-8, although headers are not meant to hold it.
        (r#"attachment; filename="Factură.pdf""#, "Factură.pdf"),
        // The last byte of "à" is a space in ISO-8859-1.
        ("attachment; filename=à", "à"),
    ] {
        assert_eq!(
            file_name(header.as_bytes()).await.as_deref(),
            Some(expected),
            "{header}"
        );
    }
    assert_eq!(
        file_name(b"attachment; filename=\"\xeen.pdf\"").await,
        Some("în.pdf".into())
    );
}

#[tokio::test]
async fn prefers_the_extended_file_name() {
    for (header, expected) in [
        (
            "attachment; filename=a.pdf; filename*=UTF-8''factur%C4%83.pdf",
            "factură.pdf",
        ),
        (
            "attachment; filename*=utf-8'ro'%E2%82%AC%201.pdf; filename=a.pdf",
            "€ 1.pdf",
        ),
        ("attachment; filename*=iso-8859-1'ro'%EEn.pdf", "în.pdf"),
        // Falls back when it cannot be decoded or has no usable name.
        (
            "attachment; filename=a.pdf; filename*=UTF-8''%C4.pdf",
            "a.pdf",
        ),
        (
            "attachment; filename=a.pdf; filename*=x-none''b.pdf",
            "a.pdf",
        ),
        ("attachment; filename=a.pdf; filename*=b.pdf", "a.pdf"),
        ("attachment; filename=a.pdf; filename*=UTF-8''..", "a.pdf"),
    ] {
        assert_eq!(
            file_name(header.as_bytes()).await.as_deref(),
            Some(expected),
            "{header}"
        );
    }
}

#[tokio::test]
async fn file_names_are_safe_to_append_to_a_path() {
    for (header, expected) in [
        (
            "attachment; filename=../../etc/passwd",
            Some(".._.._etc_passwd"),
        ),
        ("attachment; filename=INV/12.pdf", Some("INV_12.pdf")),
        (
            "attachment; filename*=UTF-8''..%2F..%5Ca%00%0A.pdf",
            Some(".._.._a__.pdf"),
        ),
        // A control character outside ASCII.
        ("attachment; filename*=ISO-8859-1''a%85.pdf", Some("a_.pdf")),
        (r#"attachment; filename="C:a.pdf""#, Some("C_a.pdf")),
        (
            r#"attachment; filename="a<b>c|d?e*f.pdf""#,
            Some("a_b_c_d_e_f.pdf"),
        ),
        (r#"attachment; filename="  a.pdf ""#, Some("a.pdf")),
        // Windows opens a device for these, whatever the case or extension.
        ("attachment; filename=NUL", Some("_NUL")),
        ("attachment; filename=con.12.pdf", Some("_con.12.pdf")),
        (r#"attachment; filename="Aux .pdf""#, Some("_Aux .pdf")),
        ("attachment; filename=COM1.pdf", Some("_COM1.pdf")),
        (
            "attachment; filename*=UTF-8''lpt%C2%B2.pdf",
            Some("_lpt².pdf"),
        ),
        ("attachment; filename=CONOUT$", Some("_CONOUT$")),
        ("attachment; filename=CONTRACT.pdf", Some("CONTRACT.pdf")),
        ("attachment; filename=COM12.pdf", Some("COM12.pdf")),
        ("attachment; filename=COM.pdf", Some("COM.pdf")),
        ("attachment; filename=.", None),
        ("attachment; filename=..", None),
        (r#"attachment; filename=" .. ""#, None),
        // Windows drops trailing dots and spaces, which leaves only the folder.
        (r#"attachment; filename="... .""#, None),
        (r#"attachment; filename="""#, None),
        ("attachment; filename=", None),
        ("attachment", None),
    ] {
        assert_eq!(
            file_name(header.as_bytes()).await.as_deref(),
            expected,
            "{header}"
        );
    }
}
