<p align="center">
 <img width="100px" src="https://raw.githubusercontent.com/TPN-Labs/keez-rust/main/.github/images/logo.png" align="center" alt="keez-rust" />
 <h2 align="center">keez-invoicing</h2>
 <p align="center">A simple Rust crate for invoicing that wraps around Keez API.</p>
</p>

# Keez wrapper using Rust

[![crates.io](https://img.shields.io/crates/v/keez-invoicing)](https://crates.io/crates/keez-invoicing)
[![docs.rs](https://img.shields.io/docsrs/keez-invoicing)](https://docs.rs/keez-invoicing)
[![Tests](https://github.com/TPN-Labs/keez-rust/actions/workflows/coverage.yml/badge.svg)](https://github.com/TPN-Labs/keez-rust/actions/workflows/coverage.yml)

The Rust counterpart of [keez-node](https://github.com/TPN-Labs/keez-node).

## Getting started

Please consult [Keez API documentation](https://app.keez.ro/help/api/content.html) for more information on how to use the API.

### Installation

```bash
cargo add keez-invoicing
cargo add tokio --features macros,rt-multi-thread
```

The crate is async and runs on [Tokio](https://tokio.rs). It requires Rust 1.85 or newer.

## Configuration

### Initialization

```rust,no_run
use keez_invoicing::{Environment, KeezClient};

#[tokio::main]
async fn main() -> Result<(), keez_invoicing::Error> {
    let client = KeezClient::new(
        "KEEZ_APPLICATION_ID",
        "KEEZ_CLIENT_ID",
        "KEEZ_SECRET",
        Environment::Live, // or Environment::Staging
    )?;

    let invoices = client.invoices().get_all(None).await?;
    println!("Got {} invoices", invoices.data.len());
    Ok(())
}
```

Access tokens are obtained and refreshed automatically. Create one client and clone it wherever it is needed: clones share the token and the connection pool.

### Options

Use `KeezClient::builder`, which takes the same arguments as `new`, to change the defaults:

| Method | Default | Description |
|--------|---------|-------------|
| `max_retries(u32)` | `3` | Maximum retries for transient failures. `0` disables retries |
| `retry_base_delay(Duration)` | 1 second | Delay before the first retry, doubled for each further one |
| `retry_non_idempotent_requests(bool)` | `false` | Also retry POST/PATCH on 5xx and network errors |
| `base_url(impl Into<String>)` | from `Environment` | Overrides the URL, e.g. to target a mock server in tests |

```rust
use keez_invoicing::{Environment, KeezClient};

# fn main() -> Result<(), keez_invoicing::Error> {
let client = KeezClient::builder("APPLICATION_ID", "CLIENT_ID", "SECRET", Environment::Staging)
    .max_retries(5)
    .build()?;
# Ok(())
# }
```

### Retry behavior

HTTP 429, 500, 502, 503, 504 and network errors are retried with exponential backoff.

Only idempotent requests (GET, PUT, DELETE) are retried on 5xx responses and network errors. POST and PATCH (e.g. creating an invoice) are retried only on HTTP 429: a rate-limited request was never processed, while after a 5xx or a network error Keez may already have applied it, and a retry could duplicate it.

Keez also reports validation errors as HTTP 500, so an invalid PUT or DELETE fails only after its retries are used up.

### Logging

The crate emits [`tracing`](https://docs.rs/tracing) events. Install any subscriber, such as `tracing-subscriber`, to see them. Credentials and tokens are never logged.

## API Reference

Full documentation is on [docs.rs](https://docs.rs/keez-invoicing).

### Invoices: `client.invoices()`

| Method | Returns | Description |
|--------|---------|-------------|
| `get_all(Option<&InvoiceFilterParams>)` | `AllInvoicesResponse` | Get all invoices with optional filtering |
| `get_by_id(id)` | `InvoiceResponse` | Get invoice by external ID |
| `create(&InvoiceRequestV2)` or `create(&InvoiceRequest)` | `String` | Create invoice, returns external ID |
| `update(id, &InvoiceRequestV2)` | `()` | Replace an existing invoice |
| `delete(id)` | `()` | Delete an invoice |
| `validate(id)` | `()` | Validate an invoice |
| `cancel(id)` | `()` | Cancel an invoice |
| `submit_efactura(id)` | `Option<String>` | Submit a validated invoice to eFactura, returns the upload index if Keez sends one |
| `send_email(recipients, id)` | `()` | Send invoice to an address, or to `SendInvoiceEmailParams` with CC/BCC |
| `download_pdf(id)` | `Vec<u8>` | Download invoice as PDF |

### Items: `client.items()`

| Method | Returns | Description |
|--------|---------|-------------|
| `get_all(Option<&ItemFilterParams>)` | `AllItemsResponse` | Get all items with optional filtering |
| `get_by_id(id)` | `ItemResponse` | Get item by external ID |
| `create(&CreateItemRequest)` | `String` | Create item, returns external ID |
| `update(id, &UpdateItemRequest)` | `()` | Replace an existing item |
| `patch(id, &PatchItemRequest)` | `()` | Partially update an item |

Amounts are [`Decimal`](https://docs.rs/rust_decimal)s, so they add up exactly. Dates are `u32`s in `YYYYMMDD` form.

## Examples

### Creating an item

```rust,no_run
use keez_invoicing::{CreateItemRequest, ItemCategory, MeasureUnit, PatchItemRequest};

# async fn run(client: keez_invoicing::KeezClient) -> Result<(), keez_invoicing::Error> {
let item_id = client
    .items()
    .create(&CreateItemRequest {
        name: "Consulting".into(),
        category_external_id: ItemCategory::Miscsrv,
        currency_code: "RON".into(),
        measure_unit_id: MeasureUnit::Hour,
        ..Default::default()
    })
    .await?;

// Change a single field
let patch = PatchItemRequest { is_active: Some(false), ..Default::default() };
client.items().patch(&item_id, &patch).await?;
# Ok(())
# }
```

### Creating an invoice

The invoice's totals are computed by adding up its lines.

```rust,no_run
use keez_invoicing::{
    Decimal, InvoiceLineItem, InvoiceRequestV2, MeasureUnit, Partner, PaymentType,
};

# async fn run(client: keez_invoicing::KeezClient) -> Result<(), keez_invoicing::Error> {
let invoice_id = client
    .invoices()
    .create(&InvoiceRequestV2::new(
        "INV",
        20260101,
        20260115,
        "RON",
        PaymentType::BankTransfer,
        Partner {
            is_legal_person: false,
            partner_name: "John Doe".into(),
            country_code: Some("RO".into()),
            country_name: Some("Romania".into()),
            county_code: Some("RO-B".into()),
            county_name: Some("Bucuresti".into()),
            city_name: Some("Sector 1".into()),
            address_details: Some("Str. Comerciala nr. 4".into()),
            ..Default::default()
        },
        vec![InvoiceLineItem {
            item_external_id: "KEEZ_ITEM_ID".into(),
            measure_unit_id: MeasureUnit::Piece,
            quantity: Decimal::from(2),
            unit_price: Decimal::new(19950, 2), // 199.50
            vat_percent: Decimal::from(21),
            original_net_amount: Decimal::from(399),
            original_vat_amount: Decimal::new(8379, 2),
            net_amount: Decimal::from(399),
            vat_amount: Decimal::new(8379, 2),
            gross_amount: Decimal::new(48279, 2),
            ..Default::default()
        }],
    ))
    .await?;
println!("Created invoice with external ID: {invoice_id}");
# Ok(())
# }
```

For other currencies, set `currency_code` and give all amounts in that currency, without an `exchange_rate`: Keez bills them as they are, so RON amounts on a EUR invoice would be billed as EUR. For amounts in two currencies, such as a RON invoice priced in EUR, also set `reference_currency_code` to the second currency, `exchange_rate`, and the `*_currency` amounts of the lines, which are in that second currency. `InvoiceRequest` is a simpler, single-item alternative kept for parity with keez-node.

### Filtering invoices

```rust,no_run
use keez_invoicing::{InvoiceFilterParams, InvoiceStatus};

# async fn run(client: keez_invoicing::KeezClient) -> Result<(), keez_invoicing::Error> {
let params = InvoiceFilterParams {
    status: Some(InvoiceStatus::Valid), // or Draft, Canceled
    from_date: Some(20260101),
    to_date: Some(20261231),
    count: Some(50),
    ..Default::default()
};
for invoice in client.invoices().get_all(Some(&params)).await?.data {
    println!("{} {:?}: {}", invoice.series, invoice.number, invoice.status);
}
# Ok(())
# }
```

### Invoice lifecycle

```rust,no_run
use keez_invoicing::SendInvoiceEmailParams;

# async fn run(client: keez_invoicing::KeezClient) -> Result<(), Box<dyn std::error::Error>> {
let invoices = client.invoices();

invoices.validate("INVOICE_ID").await?;
invoices.submit_efactura("INVOICE_ID").await?;

let pdf = invoices.download_pdf("INVOICE_ID").await?;
std::fs::write("invoice.pdf", pdf)?;

invoices.send_email("client@example.com", "INVOICE_ID").await?;
invoices
    .send_email(
        SendInvoiceEmailParams {
            to: "client@example.com".into(),
            cc: vec!["accounting@example.com".into()],
            bcc: vec![],
        },
        "INVOICE_ID",
    )
    .await?;

invoices.cancel("INVOICE_ID").await?;
# Ok(())
# }
```

### Error handling

```rust,no_run
use keez_invoicing::Error;

# async fn run(client: keez_invoicing::KeezClient) {
match client.invoices().get_by_id("INVOICE_ID").await {
    Ok(invoice) => println!("Total: {} {}", invoice.gross_amount, invoice.currency_code),
    Err(Error::Auth { message, .. }) => eprintln!("Authentication failed: {message}"),
    Err(Error::Api(error)) => eprintln!("Keez answered {:?}: {error}", error.status),
    Err(error) => eprintln!("{error}"),
}
# }
```

## Differences from keez-node

Where keez-node and the Keez documentation disagree, this crate follows the documentation:

- **Measure units** use Keez's IDs. For example, an hour is `5`; keez-node's `HOUR` is `8`, which Keez lists as kilowatt-hour.
- **Items** have `name`, `code`, `category_external_id` and `currency_code`, and no price or VAT rate.
- **Filters** are sent as Keez's `filter` expression rather than as separate query parameters.
- **Invoices** include their totals, and call their notes `comments`. The partner's identification number is also sent for single-item invoices.

The flat methods (`createInvoice`) and `setLive` have no equivalent. Use `client.invoices()` and `client.items()`, and one client per environment.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The tests run against a local mock server and need no Keez account.

### Releasing

Set `version` in `Cargo.toml`, merge, then create a GitHub release tagged `v<version>`. The crate is published to crates.io by CI, using the `CARGO_REGISTRY_TOKEN` repository secret.

## Contributing

Contributions, issues and feature requests are welcome! Pull request titles must follow [Conventional Commits](https://www.conventionalcommits.org).

## License

Copyright 2026 [TPN LABS](https://tpn-labs.com) - All rights reserved. This project is [BSD-3-Clause](LICENSE) licensed.
