//! Contract suite: notices when Keez changes the shape of an answer, or starts accepting what the
//! crate rejects on purpose.
//!
//! It creates its own records on Keez staging and cleans them up, so it is ignored by default:
//!
//! ```bash
//! cargo test --test staging -- --ignored --test-threads=1
//! ```
//!
//! This repository is public, and so may be the output of this suite. Report field names, counts
//! and HTTP statuses, never an answer of Keez. That rules out `unwrap` on the result of a call and
//! `assert_eq!` on what it returned.

mod common;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::AssertUnwindSafe;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Datelike};
use futures_util::FutureExt;
use keez_invoicing::{
    CreateItemRequest, DiscountType, Environment, Error, InvoiceFilterParams, InvoiceLineItem,
    InvoiceRequestV2, InvoiceResponse, InvoiceStatus, ItemCategory, ItemFilterParams, KeezClient,
    MeasureUnit, PatchItemRequest, PaymentType,
};
use reqwest::{RequestBuilder, StatusCode};
use rust_decimal::dec;
use serde_json::{Value, json};

/// The error says what is wrong, without any data of the staging account.
type Check<T = ()> = Result<T, String>;

macro_rules! fixture {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("fixtures/staging/", $name, ".json")),
        )
    };
}

#[tokio::test]
#[ignore = "creates records on Keez staging, and needs credentials for it"]
async fn items_and_invoices() {
    let staging = Staging::connect().await.unwrap_or_else(|e| panic!("{e}"));
    let mut problems = Vec::new();
    macro_rules! run {
        ($($check:ident)*) => {
            $(
                // Also continues after a panic, to get to the clean-up.
                let result = AssertUnwindSafe(staging.$check()).catch_unwind().await;
                if let Err(problem) = result.unwrap_or_else(|_| Err("panicked".to_owned())) {
                    problems.push(format!("{}: {problem}", stringify!($check)));
                }
            )*
        };
    }
    run! { create_item }
    // The invoices need the item.
    if problems.is_empty() {
        run! {
            item
            ron_invoice
            ron_invoice_priced_in_eur
            invoice_with_a_discount
            keez_drops_amounts_without_a_reference_currency
            keez_rejects_a_natural_person_without_an_address
        }
    }
    problems.extend(clean_up(&staging.client, &staging.run_id, &staging.created.take()).await);
    assert!(
        problems.is_empty(),
        "{} problems in run {}, which is part of the names of its records:\n{}",
        problems.len(),
        staging.run_id,
        problems.join("\n")
    );
}

#[tokio::test]
#[ignore = "needs credentials for Keez staging"]
async fn nomenclatures_match_the_enums() {
    async fn check() -> Check {
        let [app_id, client_eid, secret] = credentials(|name| std::env::var(name).ok())?;
        let client = KeezClient::new(app_id, client_eid, secret, Environment::Staging)
            .map_err(|e| describe(&e))?;
        let nomenclature = client.nomenclature();
        let units = nomenclature.measure_units().await;
        let units = units.map_err(|e| describe(&e))?;
        compare_ids(
            "MeasureUnit",
            units.iter().map(|unit| unit.id.into()),
            |id| !matches!(MeasureUnit::from(id), MeasureUnit::Other(_)),
        )?;
        let types = nomenclature.payment_types().await;
        let types = types.map_err(|e| describe(&e))?;
        compare_ids(
            "PaymentType",
            types.iter().map(|payment| payment.id.into()),
            |id| !matches!(PaymentType::from(id), PaymentType::Other(_)),
        )
    }
    check().await.unwrap_or_else(|e| panic!("{e}"));
}

/// What a run created on staging.
///
/// An ID is `None` until Keez answers. If that answer is lost, the record may exist nevertheless.
#[derive(Default)]
struct Created {
    item: Option<String>,
    /// The ID of the invoice in each series.
    invoices: BTreeMap<String, Option<String>>,
}

/// The staging account, and what this run created in it.
struct Staging {
    client: KeezClient,
    raw: RawClient,
    /// Unique per run, because staging keeps the records of earlier runs. Without spaces, which
    /// Keez rejects in a series.
    run_id: String,
    today: u32,
    created: RefCell<Created>,
}

impl Staging {
    async fn connect() -> Check<Self> {
        let [app_id, client_eid, secret] = credentials(|name| std::env::var(name).ok())?;
        let raw = RawClient::new(&app_id, &client_eid, &secret).await?;
        let client = KeezClient::new(app_id, client_eid, secret, Environment::Staging)
            .map_err(|e| describe(&e))?;
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("the clock is set")
            .as_secs();
        let today = DateTime::from_timestamp(now as i64, 0).expect("the clock is set");
        Ok(Self {
            client,
            raw,
            run_id: format!("{now:X}"),
            // Not a fixed date: Keez does not validate an invoice in a closed fiscal month.
            today: today.year() as u32 * 10_000 + today.month() * 100 + today.day(),
            created: RefCell::default(),
        })
    }

    async fn create_item(&self) -> Check {
        let id = self.client.items().create(&new_item(&self.run_id)).await;
        self.created.borrow_mut().item = Some(id.map_err(|e| describe(&e))?);
        Ok(())
    }

    fn item_id(&self) -> String {
        self.created.borrow().item.clone().unwrap_or_default()
    }

    /// To be called without an ID before an invoice is sent, and again once its ID is known.
    fn track(&self, series: &str, id: Option<&str>) {
        let id = id.map(str::to_owned);
        self.created
            .borrow_mut()
            .invoices
            .insert(series.to_owned(), id);
    }

    async fn item(&self) -> Check {
        let sent = new_item(&self.run_id);
        let code = sent.code.clone().unwrap_or_default();
        let id = self.item_id();
        let items = self.client.items();
        let item = items.get_by_id(&id).await;
        let item = item.map_err(|e| describe(&e))?;
        expect(&[
            ("external_id", item.external_id == id),
            ("name", item.name == sent.name),
            ("code", item.code == sent.code),
            (
                "category_external_id",
                item.category_external_id == Some(sent.category_external_id),
            ),
            (
                "measure_unit_id",
                item.measure_unit_id == Some(sent.measure_unit_id),
            ),
            ("is_active", item.is_active == Some(true)),
        ])?;

        let filter = ItemFilterParams {
            code: sent.code,
            ..Default::default()
        };
        let listed = items.get_all(Some(&filter)).await;
        let listed = listed.map_err(|e| describe(&e))?.data;
        only_own(listed.iter().map(|item| item.external_id.as_str()), &id)?;

        let raw = self.raw.get(&format!("items/{id}"), None).await;
        compare_fields(fixture!("item"), &raw?)?;
        let filter = format!("code[eq]:{code}");
        let raw = self.raw.get("items", Some(&filter)).await;
        compare_fields(fixture!("item-list"), &raw?)
    }

    async fn ron_invoice(&self) -> Check {
        let request = self.request("R", common::line());
        let (id, invoice) = self.create(&request).await?;
        expect(&[
            ("status", invoice.status.as_deref() == Some("Draft")),
            ("net_amount", invoice.net_amount == dec!(100)),
            ("vat_amount", invoice.vat_amount == dec!(21)),
            ("gross_amount", invoice.gross_amount == dec!(121)),
        ])?;
        self.compare_invoice(fixture!("invoice-ron"), &id).await?;

        let invoices = self.client.invoices();
        invoices.validate(&id).await.map_err(|e| describe(&e))?;
        let filter = InvoiceFilterParams {
            status: Some(InvoiceStatus::Valid),
            series: Some(request.series.clone()),
            ..Default::default()
        };
        self.only_lists(&filter, &id).await?;
        // It is no longer a draft, and an empty list has its own paging numbers.
        let filter = InvoiceFilterParams {
            status: Some(InvoiceStatus::Draft),
            ..filter
        };
        let drafts = invoices.get_all(Some(&filter)).await;
        let drafts = drafts.map_err(|e| describe(&e))?;
        expect(&[
            ("data of an empty list", drafts.data.is_empty()),
            ("last of an empty list", drafts.last.is_none()),
            (
                "records_count of an empty list",
                drafts.records_count == Some(0),
            ),
        ])?;
        let filter = format!("series:{}", request.series);
        let raw = self.raw.get("invoices", Some(&filter)).await;
        compare_fields(fixture!("invoice-list"), &raw?)?;

        let pdf = invoices.download_pdf(&id).await;
        let pdf = pdf.map_err(|e| describe(&e))?;
        expect(&[("start of the PDF", pdf.starts_with(b"%PDF-"))])?;

        if let Ok(to) = std::env::var("KEEZ_STAGING_EMAIL_TO") {
            let sent = invoices.send_email(to, &id).await;
            sent.map_err(|e| describe(&e))?;
        }
        Ok(())
    }

    async fn ron_invoice_priced_in_eur(&self) -> Check {
        let line = InvoiceLineItem {
            unit_price: dec!(497.67),
            original_net_amount: dec!(497.67),
            original_vat_amount: dec!(104.51),
            net_amount: dec!(497.67),
            vat_amount: dec!(104.51),
            gross_amount: dec!(602.18),
            unit_price_currency: Some(dec!(100)),
            original_net_amount_currency: Some(dec!(100)),
            original_vat_amount_currency: Some(dec!(21)),
            net_amount_currency: Some(dec!(100)),
            vat_amount_currency: Some(dec!(21)),
            gross_amount_currency: Some(dec!(121)),
            ..common::line()
        };
        let request = InvoiceRequestV2 {
            reference_currency_code: Some("EUR".into()),
            exchange_rate: Some(dec!(4.9767)),
            ..self.request("E", line)
        };
        let (id, invoice) = self.create(&request).await?;
        expect(&[
            ("currency_code", invoice.currency_code == "RON"),
            (
                "reference_currency_code",
                invoice.reference_currency_code == request.reference_currency_code,
            ),
            (
                "exchange_rate",
                invoice.exchange_rate == request.exchange_rate,
            ),
            ("gross_amount", invoice.gross_amount == dec!(602.18)),
            (
                "gross_amount_currency",
                invoice.gross_amount_currency == Some(dec!(121)),
            ),
        ])?;
        self.compare_invoice(fixture!("invoice-eur"), &id).await
    }

    async fn invoice_with_a_discount(&self) -> Check {
        let line = InvoiceLineItem {
            discount_type: Some(DiscountType::Percent),
            discount_percent: Some(dec!(10)),
            discount_value_on_net: Some(true),
            discount_net_value: Some(dec!(10)),
            discount_vat_value: Some(dec!(2.1)),
            discount_gross_value: Some(dec!(12.1)),
            net_amount: dec!(90),
            vat_amount: dec!(18.9),
            gross_amount: dec!(108.9),
            ..common::line()
        };
        let request = InvoiceRequestV2 {
            discount_type: line.discount_type,
            discount_percent: line.discount_percent,
            ..self.request("D", line)
        };
        let (id, invoice) = self.create(&request).await?;
        expect(&[
            (
                "original_net_amount",
                invoice.original_net_amount == Some(dec!(100)),
            ),
            (
                "discount_gross_value",
                invoice.discount_gross_value == Some(dec!(12.1)),
            ),
            ("gross_amount", invoice.gross_amount == dec!(108.9)),
        ])?;
        self.compare_invoice(fixture!("invoice-discount"), &id)
            .await
    }

    /// Why the crate refuses a rate or `*_currency` amounts without a reference currency: Keez
    /// bills the plain amounts, here 482, in EUR. If this fails, revisit
    /// `src/invoices/currency.rs`.
    async fn keez_drops_amounts_without_a_reference_currency(&self) -> Check {
        let body = self.body_that_the_crate_refuses("F");
        let id = match self.create_raw(&self.series("F"), &body).await? {
            Ok(id) => id,
            Err((status, _)) => return Err(format!("Keez now rejects it (HTTP {status})")),
        };
        let invoice = self.client.invoices().get_by_id(&id).await;
        let invoice = invoice.map_err(|e| describe(&e))?;
        expect(&[
            ("currency_code", invoice.currency_code == "EUR"),
            (
                "reference_currency_code",
                invoice.reference_currency_code.as_deref() == Some("EUR"),
            ),
            ("exchange_rate", invoice.exchange_rate == Some(dec!(1))),
            ("gross_amount", invoice.gross_amount == dec!(583.22)),
            (
                "gross_amount_currency",
                invoice.gross_amount_currency.is_none(),
            ),
        ])
    }

    /// Why the crate requires the address. If this fails, revisit `src/invoices/validate.rs`.
    ///
    /// The other guard sends the same invoice with an address, which Keez accepts. Keez documents
    /// a CNP as an alternative to the address, and rejects the two people with different codes.
    async fn keez_rejects_a_natural_person_without_an_address(&self) -> Check {
        let mut foreign = self.body_that_the_crate_refuses("N");
        foreign["partner"]
            .as_object_mut()
            .expect("the partner is an object")
            .remove("addressDetails");
        let mut romanian = self.body_that_the_crate_refuses("P");
        romanian["partner"] = json!({
            "isLegalPerson": false,
            "partnerName": format!("Contract test partner {}", self.run_id),
            // Invented: it belongs to somebody born in 2099.
            "identificationNumber": "5991231400014",
            "countryCode": "RO",
            "countryName": "Romania",
            "countyCode": "RO-B",
            "countyName": "Bucuresti",
            "cityName": "Sector 1",
        });
        let mut problems = Vec::new();
        for (suffix, person, body) in [
            ("N", "a foreign person", foreign),
            ("P", "a Romanian with a CNP", romanian),
        ] {
            match self.create_raw(&self.series(suffix), &body).await? {
                Ok(_) => problems.push(format!("Keez now accepts {person}")),
                Err((_, answer)) if names_the_address(&answer) => {}
                Err((status, _)) => problems.push(format!(
                    "Keez rejects {person} for another reason than the address (HTTP {status})"
                )),
            }
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join("; "))
        }
    }

    /// An invoice in EUR for a natural person abroad, with a second set of amounts but without
    /// the currency they are in.
    fn body_that_the_crate_refuses(&self, suffix: &str) -> Value {
        let amounts = json!({
            "originalNetAmount": 482,
            "originalVatAmount": 101.22,
            "netAmount": 482,
            "vatAmount": 101.22,
            "grossAmount": 583.22,
            "originalNetAmountCurrency": 100,
            "originalVatAmountCurrency": 21,
            "netAmountCurrency": 100,
            "vatAmountCurrency": 21,
            "grossAmountCurrency": 121,
        });
        let mut line = json!({
            "itemExternalId": self.item_id(),
            "measureUnitId": 1,
            "quantity": 1,
            "unitPrice": 482,
            "unitPriceCurrency": 100,
            "vatPercent": 21,
        });
        let mut body = json!({
            "series": self.series(suffix),
            "documentDate": self.today,
            "dueDate": self.today,
            "vatOnCollection": false,
            "currencyCode": "EUR",
            "exchangeRate": 4.82,
            "paymentTypeId": 3,
            "partner": {
                "isLegalPerson": false,
                "partnerName": format!("Contract test partner {}", self.run_id),
                "countryCode": "DE",
                "countryName": "Germania",
                "countyName": "Berlin",
                "cityName": "Berlin",
                "addressDetails": "Beispielstr. 1",
            },
        });
        // The totals have the same names as the amounts of the only line.
        for (field, amount) in amounts.as_object().into_iter().flatten() {
            line[field] = amount.clone();
            body[field] = amount.clone();
        }
        body["invoiceDetails"] = json!([line]);
        body
    }

    /// Each invoice has its own series, because Keez only deletes the last invoice of one.
    /// A series has at most 10 characters.
    fn series(&self, suffix: &str) -> String {
        format!("C{}{suffix}", self.run_id)
    }

    fn request(&self, suffix: &str, line: InvoiceLineItem) -> InvoiceRequestV2 {
        InvoiceRequestV2 {
            series: self.series(suffix),
            document_date: self.today,
            due_date: self.today,
            ..common::invoice(vec![InvoiceLineItem {
                item_external_id: self.item_id(),
                ..line
            }])
        }
    }

    /// Creates an invoice, and reads it back by its ID and in a filtered list.
    async fn create(&self, request: &InvoiceRequestV2) -> Check<(String, InvoiceResponse)> {
        let invoices = self.client.invoices();
        self.track(&request.series, None);
        let id = invoices.create(request).await.map_err(|e| describe(&e))?;
        self.track(&request.series, Some(&id));
        let invoice = invoices.get_by_id(&id).await.map_err(|e| describe(&e))?;
        expect(&[
            ("series", invoice.series == request.series),
            ("document_date", invoice.document_date == self.today),
        ])?;
        let filter = InvoiceFilterParams {
            series: Some(request.series.clone()),
            ..Default::default()
        };
        self.only_lists(&filter, &id).await?;
        Ok((id, invoice))
    }

    /// Creates an invoice that the crate refuses to send. Returns its ID, or how Keez rejected it.
    async fn create_raw(
        &self,
        series: &str,
        body: &Value,
    ) -> Check<Result<String, (StatusCode, Value)>> {
        self.track(series, None);
        let result = self.raw.create_invoice(body).await?;
        if let Ok(id) = &result {
            self.track(series, Some(id));
        }
        Ok(result)
    }

    async fn only_lists(&self, filter: &InvoiceFilterParams, id: &str) -> Check {
        let listed = self.client.invoices().get_all(Some(filter)).await;
        let listed = listed.map_err(|e| describe(&e))?.data;
        only_own(listed.iter().map(|row| row.external_id.as_str()), id)
    }

    async fn compare_invoice(&self, fixture: (&str, &str), id: &str) -> Check {
        let raw = self.raw.get(&format!("invoices/{id}"), None).await?;
        compare_fields(fixture, &raw)
    }
}

fn new_item(run_id: &str) -> CreateItemRequest {
    CreateItemRequest {
        name: format!("Contract test item {run_id}"),
        code: Some(format!("CT_{run_id}")),
        category_external_id: ItemCategory::Miscsrv,
        currency_code: "RON".into(),
        ..Default::default()
    }
}

/// Sends and reads bodies as they are: the crate only returns the fields it knows, and refuses
/// some invoices.
struct RawClient {
    http: reqwest::Client,
    token: String,
    /// Up to and including the client EID.
    url: String,
}

impl RawClient {
    async fn new(app_id: &str, client_eid: &str, secret: &str) -> Check<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|_| "failed to create the HTTP client")?;
        let host = Environment::Staging.base_url();
        let request = http.post(format!("{host}/idp/connect/token")).form(&[
            ("client_id", format!("app{app_id}").as_str()),
            ("client_secret", secret),
            ("grant_type", "client_credentials"),
            ("scope", "public-api"),
        ]);
        let (status, answer) = Self::send(request).await?;
        let token = answer["access_token"]
            .as_str()
            .ok_or_else(|| format!("Keez staging gave no token (HTTP {status})"))?;
        Ok(Self {
            http,
            token: token.to_owned(),
            url: format!("{host}{}/{client_eid}", common::API),
        })
    }

    async fn get(&self, path: &str, filter: Option<&str>) -> Check<Value> {
        let request = self
            .http
            .get(format!("{}/{path}", self.url))
            .query(&filter.map(|filter| [("filter", filter)]))
            .bearer_auth(&self.token);
        match Self::send(request).await? {
            (status, answer) if status.is_success() => Ok(answer),
            (status, _) => Err(format!("a raw read failed (HTTP {status})")),
        }
    }

    /// Returns the ID of the invoice, or how Keez rejected it.
    async fn create_invoice(&self, body: &Value) -> Check<Result<String, (StatusCode, Value)>> {
        let request = self
            .http
            .post(format!("{}/invoices", self.url))
            .json(body)
            .bearer_auth(&self.token);
        let (status, answer) = Self::send(request).await?;
        if !status.is_success() {
            return Ok(Err((status, answer)));
        }
        let id = answer["externalId"].as_str();
        let id = id.ok_or("Keez accepted a raw invoice without returning its ID")?;
        Ok(Ok(id.to_owned()))
    }

    /// Without the cause of a failure, which has the URL and so the client EID.
    async fn send(request: RequestBuilder) -> Check<(StatusCode, Value)> {
        let response = request.send().await;
        let response = response.map_err(|_| "no answer to a raw request")?;
        let status = response.status();
        let answer = response.json().await;
        let answer = answer.map_err(|_| format!("an unreadable raw answer (HTTP {status})"))?;
        Ok((status, answer))
    }
}

/// Runs every step, also after one fails, and returns all problems.
async fn clean_up(client: &KeezClient, run_id: &str, created: &Created) -> Vec<String> {
    let mut problems = Vec::new();
    for (series, id) in &created.invoices {
        let ids = match id {
            Some(id) => vec![id.clone()],
            None => find_invoices(client, series).await.unwrap_or_else(|error| {
                problems.push(format!("clean-up: {}", describe(&error)));
                Vec::new()
            }),
        };
        for id in ids {
            // Only drafts can be deleted, and only validated invoices can be canceled.
            let Err(delete) = client.invoices().delete(&id).await else {
                continue;
            };
            if let Err(cancel) = client.invoices().cancel(&id).await {
                let (delete, cancel) = (describe(&delete), describe(&cancel));
                problems.push(format!("clean-up: {delete}, then {cancel}"));
            }
        }
    }
    let items = match &created.item {
        Some(id) => vec![id.clone()],
        None => find_items(client, run_id).await.unwrap_or_else(|error| {
            problems.push(format!("clean-up: {}", describe(&error)));
            Vec::new()
        }),
    };
    // Keez has no call that deletes an item.
    let inactive = PatchItemRequest {
        is_active: Some(false),
        ..Default::default()
    };
    for id in items {
        if let Err(error) = client.items().patch(&id, &inactive).await {
            problems.push(format!("clean-up: {}", describe(&error)));
        }
    }
    problems
}

/// The IDs of the invoices in a series.
///
/// The series is compared again, so that a filter that Keez ignores cannot select the other
/// invoices of the account for the clean-up.
async fn find_invoices(client: &KeezClient, series: &str) -> Result<Vec<String>, Error> {
    let filter = InvoiceFilterParams {
        series: Some(series.to_owned()),
        ..Default::default()
    };
    let rows = client.invoices().get_all(Some(&filter)).await?.data;
    let own = rows.into_iter().filter(|row| row.series == series);
    Ok(own.map(|row| row.external_id).collect())
}

/// Like [`find_invoices`], for the item of a run.
async fn find_items(client: &KeezClient, run_id: &str) -> Result<Vec<String>, Error> {
    let code = new_item(run_id).code;
    let filter = ItemFilterParams {
        code: code.clone(),
        ..Default::default()
    };
    let rows = client.items().get_all(Some(&filter)).await?.data;
    let own = rows.into_iter().filter(|item| item.code == code);
    Ok(own.map(|item| item.external_id).collect())
}

/// `read` is how to get an environment variable. A blank one counts as missing.
fn credentials(read: impl Fn(&str) -> Option<String>) -> Check<[String; 3]> {
    let names = [
        "KEEZ_STAGING_APP_ID",
        "KEEZ_STAGING_CLIENT_EID",
        "KEEZ_STAGING_SECRET",
    ];
    let values = names.map(|name| read(name).unwrap_or_default().trim().to_owned());
    let missing: Vec<_> = names
        .into_iter()
        .zip(&values)
        .filter(|(_, value)| value.is_empty())
        .map(|(name, _)| name)
        .collect();
    if missing.is_empty() {
        Ok(values)
    } else {
        Err(format!("The staging suite needs {}", missing.join(", ")))
    }
}

/// Which call failed and how, without the message, which repeats the answer of Keez.
fn describe(error: &Error) -> String {
    let call = error.operation().unwrap_or(match error {
        Error::Validation { .. } => "the crate's own validation",
        _ => "authentication",
    });
    match error.status() {
        Some(status) => format!("{call} failed (HTTP {})", status.as_u16()),
        None => format!("{call} failed"),
    }
}

/// Names the fields that do not have the expected value.
fn expect(fields: &[(&str, bool)]) -> Check {
    let wrong: Vec<_> = fields
        .iter()
        .filter(|(_, is_expected)| !is_expected)
        .map(|(field, _)| *field)
        .collect();
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!("unexpected {}", wrong.join(", ")))
    }
}

/// Fails unless a filtered list has the record of this run and no other.
fn only_own<'a>(ids: impl IntoIterator<Item = &'a str>, own: &str) -> Check {
    let ids: Vec<_> = ids.into_iter().collect();
    if ids == [own] {
        return Ok(());
    }
    let own = ids.iter().filter(|id| **id == own).count();
    Err(format!(
        "expected only the record of this run in the list, got it {own} times among {} rows",
        ids.len()
    ))
}

/// Compares the IDs of a nomenclature, which are the same for every account, with an enum.
fn compare_ids(
    name: &str,
    ids: impl Iterator<Item = u32>,
    is_known: impl Fn(u32) -> bool,
) -> Check {
    let ids: BTreeSet<u32> = ids.collect();
    let known: BTreeSet<u32> = (0..1000).filter(|id| is_known(*id)).collect();
    if ids == known {
        return Ok(());
    }
    Err(format!(
        "{name} lacks the IDs {:?}, and Keez no longer has {:?}",
        ids.difference(&known).collect::<Vec<_>>(),
        known.difference(&ids).collect::<Vec<_>>()
    ))
}

/// Whether Keez rejected an invoice because of the partner's address.
fn names_the_address(answer: &Value) -> bool {
    let errors = answer["errors"].as_array();
    errors.into_iter().flatten().any(|error| {
        let code = error["code"].as_str();
        code.is_some_and(|code| code.contains("ADDRESS"))
    })
}

/// Fails if an answer does not have exactly the fields of the fixture, whatever their values.
fn compare_fields((name, fixture): (&str, &str), answer: &Value) -> Check {
    let fixture = serde_json::from_str(fixture).expect("the fixture is JSON");
    let (expected, actual) = (field_names(&fixture), field_names(answer));
    let list = |label: &str, a: &BTreeSet<String>, b: &BTreeSet<String>| {
        let fields: Vec<_> = a.difference(b).map(String::as_str).collect();
        (!fields.is_empty()).then(|| format!("{label} {}", fields.join(", ")))
    };
    let missing = list("missing", &expected, &actual);
    let new = list("new", &actual, &expected);
    let differences: Vec<_> = missing.into_iter().chain(new).collect();
    if differences.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the fields differ from tests/fixtures/staging/{name}.json: {}",
        differences.join("; ")
    ))
}

/// The path of every field, e.g. `invoiceDetails[].netAmount`. The elements of an array count
/// as one.
fn field_names(value: &Value) -> BTreeSet<String> {
    fn collect(value: &Value, path: &str, names: &mut BTreeSet<String>) {
        match value {
            Value::Object(fields) => {
                for (field, value) in fields {
                    let separator = if path.is_empty() { "" } else { "." };
                    let path = format!("{path}{separator}{field}");
                    collect(value, &path, names);
                    names.insert(path);
                }
            }
            Value::Array(elements) => {
                for element in elements {
                    collect(element, &format!("{path}[]"), names);
                }
            }
            _ => {}
        }
    }
    let mut names = BTreeSet::new();
    collect(value, "", &mut names);
    names
}

/// Checks of this suite itself, which run without credentials.
mod offline {
    use super::*;

    #[test]
    fn missing_credentials_are_named() {
        let all = |name: &str| Some(name.to_lowercase());
        assert_eq!(
            credentials(all).unwrap(),
            [
                "keez_staging_app_id",
                "keez_staging_client_eid",
                "keez_staging_secret"
            ]
        );
        let some = |name: &str| match name {
            "KEEZ_STAGING_APP_ID" => Some("app".to_owned()),
            "KEEZ_STAGING_SECRET" => Some(" ".to_owned()),
            _ => None,
        };
        assert_eq!(
            credentials(some).unwrap_err(),
            "The staging suite needs KEEZ_STAGING_CLIENT_EID, KEEZ_STAGING_SECRET"
        );
    }

    #[test]
    fn fields_are_named_by_their_path_and_never_with_their_value() {
        let answer =
            json!({"id": "private", "lines": [{"a": 1}, {"a": 2, "b": null}], "empty": []});
        assert_eq!(
            field_names(&answer).into_iter().collect::<Vec<_>>(),
            ["empty", "id", "lines", "lines[].a", "lines[].b"]
        );
        assert_eq!(field_names(&json!([{"id": 1}])).len(), 1);
    }

    #[test]
    fn a_changed_answer_is_reported_with_the_fields_that_differ() {
        let fixture = r#"{"id": 1, "partner": {"name": "recorded"}}"#;
        let same = json!({"id": 2, "partner": {"name": "private"}});
        assert_eq!(compare_fields(("invoice", fixture), &same), Ok(()));
        let changed = json!({"id": "private", "partner": {"title": "private"}});
        assert_eq!(
            compare_fields(("invoice", fixture), &changed).unwrap_err(),
            "the fields differ from tests/fixtures/staging/invoice.json: \
             missing partner.name; new partner.title"
        );
    }

    #[test]
    fn a_list_with_other_records_is_reported_by_counts_only() {
        assert_eq!(only_own(["own"], "own"), Ok(()));
        for (ids, problem) in [
            (vec![], "0 times among 0 rows"),
            (vec!["private"], "0 times among 1 rows"),
            (vec!["own", "private"], "1 times among 2 rows"),
        ] {
            let error = only_own(ids, "own").unwrap_err();
            assert_eq!(
                error,
                format!("expected only the record of this run in the list, got it {problem}")
            );
        }
    }

    #[tokio::test]
    async fn clean_up_runs_every_step_and_reports_all_that_failed() {
        let (server, client) = common::setup().await;
        let private = || json!({"Message": "private"});
        common::mock(&server, "DELETE", common::INVOICES, 400, private()).await;
        let cancel = format!("{}/canceled", common::INVOICES);
        common::mock(&server, "POST", &cancel, 400, private()).await;
        let created = Created {
            item: Some("item".into()),
            invoices: ["A", "B"]
                .map(|s| (s.to_owned(), Some(s.to_owned())))
                .into(),
        };
        let invoice_problem = "clean-up: invoices.delete failed (HTTP 400), then \
                               invoices.cancel failed (HTTP 400)";
        assert_eq!(
            clean_up(&client, "RUN", &created).await,
            [
                invoice_problem,
                invoice_problem,
                "clean-up: items.get_by_id failed (HTTP 404)"
            ]
        );
    }

    /// The answer to a create call can get lost after Keez has created the record.
    #[tokio::test]
    async fn clean_up_finds_records_without_a_known_id_but_only_those_of_the_run() {
        let (server, client) = common::setup().await;
        let invoice = |id: &str, series: &str| {
            json!({"externalId": id, "series": series, "documentDate": 20260101,
                   "status": "Draft", "currencyCode": "RON"})
        };
        // As if Keez ignored the filters.
        let invoices = json!({"data": [invoice("own", "S"), invoice("other", "INV")]});
        common::mock(&server, "GET", common::INVOICES, 200, invoices).await;
        let items = json!([
            {"externalId": "own", "name": "a", "code": "CT_RUN"},
            {"externalId": "other", "name": "b", "code": "X"},
        ]);
        common::mock(&server, "GET", "/client-eid/items", 200, items).await;
        let item = json!({"externalId": "own", "name": "a", "measureUnitId": 1});
        common::mock(&server, "GET", "/client-eid/items/own", 200, item).await;
        common::mock(&server, "PATCH", "/client-eid/items/own", 200, json!({})).await;
        common::mock(&server, "DELETE", common::INVOICES, 200, json!({})).await;

        let created = Created {
            item: None,
            invoices: [("S".to_owned(), None)].into(),
        };
        assert!(clean_up(&client, "RUN", &created).await.is_empty());

        let requests = common::api_requests(&server).await;
        let changes: Vec<_> = requests
            .iter()
            .filter(|request| request.method.as_str() != "GET")
            .map(|request| (request.method.as_str(), request.body_json().unwrap()))
            .collect();
        assert_eq!(
            changes,
            [
                ("DELETE", json!({"externalId": "own"})),
                ("PATCH", json!({"isActive": false, "measureUnitId": 1})),
            ]
        );
    }

    #[tokio::test]
    async fn errors_are_described_without_the_answer_of_keez() {
        let (server, client) = common::setup().await;
        let body = json!({"Code": "VALIDATION_ERROR", "Message": "private"});
        common::mock(&server, "GET", "/client-eid/invoices/inv", 400, body).await;
        let error = client.invoices().get_by_id("inv").await.unwrap_err();
        assert!(error.to_string().contains("private"));
        assert_eq!(describe(&error), "invoices.get_by_id failed (HTTP 400)");
    }
}
