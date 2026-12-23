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

Coming from version 0.1.0? Read [Upgrading from 0.1](#upgrading-from-01) first.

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
| `retry_base_delay(Duration)` | 1 second | Longest random delay before the first retry. Doubles on every retry |
| `retry_max_delay(Duration)` | 30 seconds | Longest delay before any retry, even if Keez asks for more in `Retry-After` |
| `timeout(Option<Duration>)` | 30 seconds | Time limit for each attempt of a request, including token requests. `None` is no limit. PDF downloads always get at least 60 seconds |
| `retry_non_idempotent_requests(bool)` | `false` | Also retry POST and PATCH on HTTP 502, 503 and 504 and on network errors |
| `base_url(impl Into<String>)` | from `Environment` | Overrides the URL, e.g. to target a mock server in tests |

```rust
use std::time::Duration;

use keez_invoicing::{Environment, KeezClient};

# fn main() -> Result<(), keez_invoicing::Error> {
let client = KeezClient::builder("APPLICATION_ID", "CLIENT_ID", "SECRET", Environment::Staging)
    .max_retries(5)
    .retry_base_delay(Duration::from_millis(500))
    .retry_max_delay(Duration::from_secs(10))
    .timeout(Some(Duration::from_secs(15)))
    .build()?;
# Ok(())
# }
```

### Retry behavior

HTTP 429, 502, 503, 504 and network errors are retried, up to `max_retries` times.

- **Which requests:** GET, PUT and DELETE are retried on all of these. POST and PATCH, e.g. creating an invoice, are retried only on HTTP 429: a rate-limited request was never processed, while after another failure Keez may already have applied it, and a retry could duplicate it. `retry_non_idempotent_requests(true)` retries them on the other failures too.
- **HTTP 500 is never retried**, whatever the method and the options. Keez reports validation errors with it, such as an item name that is already in use, so the same request would only be rejected again.
- **Delay:** random, between 0 and `retry_base_delay`, which doubles on every retry: up to 1, 2 and 4 seconds by default. This keeps requests that failed together from being retried together.
- **`Retry-After`** on HTTP 429 and 503 is respected: the random delay is added to the time that Keez asks for. The total never exceeds `retry_max_delay`. If Keez asks for more than that, the delay is `retry_max_delay`, shortened by a random part of at most half of it.
- **Token requests** are POST requests, but safe to repeat, so they are retried like a GET. Rejected credentials are not retried.
- **HTTP 401:** Keez can reject a token before it expires. The client then gets a new token and repeats the request once, for every method and whatever `max_retries` is. A second 401 is returned as an `Error::Api`. If no new token can be obtained, the error is an `Error::Auth`.

### Canceling a call

Drop the future to cancel a call, including any wait before a retry. To limit the total time of a call, retries included, wrap it in `tokio::time::timeout`, which needs Tokio's `time` feature:

```rust,no_run
use std::time::Duration;

# async fn run(client: keez_invoicing::KeezClient) -> Result<(), Box<dyn std::error::Error>> {
let limit = Duration::from_secs(10);
let invoice = tokio::time::timeout(limit, client.invoices().get_by_id("INVOICE_ID")).await??;
# Ok(())
# }
```

Canceling does not undo a request that was already sent: Keez may still apply it.

### Logging

The crate emits [`tracing`](https://docs.rs/tracing) events: failed requests as errors, retries as warnings, and token refreshes as debug messages. Install any subscriber, such as `tracing-subscriber`, to see them. Credentials and tokens are never logged.

## API Reference

Full documentation is on [docs.rs](https://docs.rs/keez-invoicing).

Amounts are [`Decimal`](https://docs.rs/rust_decimal)s, so they add up exactly. Dates are `u32`s in `YYYYMMDD` form.

### Invoices: `client.invoices()`

| Method | Returns | Description |
|--------|---------|-------------|
| `get_all(Option<&InvoiceFilterParams>)` | `AllInvoicesResponse` | Get all invoices with optional [filtering](#invoicefilterparams) |
| `iterate(Option<&InvoiceFilterParams>, page_size)` | `Stream` of `ShortInvoiceResponse` | Iterate over all matching invoices, [page by page](#iterating-over-large-lists) |
| `get_by_id(id)` | `InvoiceResponse` | Get invoice by external ID |
| `create(&InvoiceRequestV2)` | `String` | Create invoice, returns external ID |
| `update(id, &InvoiceRequestV2)` | `()` | Replace an existing invoice |
| `delete(id)` | `()` | Delete an invoice |
| `validate(id)` | `()` | Validate an invoice, turning a draft into a final invoice |
| `cancel(id)` | `()` | Cancel an invoice |
| `submit_efactura(id)` | `Option<String>` | Submit a validated invoice to eFactura. Returns the upload index, or else the external ID, if Keez sends one |
| `send_email(recipients, id)` | `()` | Send invoice to an address, or to `SendInvoiceEmailParams` with CC/BCC |
| `download_pdf(id)` | `Vec<u8>` | Download invoice as PDF |
| `download_pdf_file(id)` | `InvoicePdfFile` | Download invoice as PDF, with its file name and content type |

### Items: `client.items()`

| Method | Returns | Description |
|--------|---------|-------------|
| `get_all(Option<&ItemFilterParams>)` | `AllItemsResponse` | Get all items with optional [filtering](#itemfilterparams) |
| `iterate(Option<&ItemFilterParams>, page_size)` | `Stream` of `ItemResponse` | Iterate over all matching items, [page by page](#iterating-over-large-lists) |
| `get_by_id(id)` | `ItemResponse` | Get item by external ID |
| `create(&CreateItemRequest)` | `String` | Create item, returns external ID |
| `create_with_id(id, &CreateItemRequest)` | `String` | Create item with an external ID of your choice. **Overwrites an existing item with this ID** |
| `update(id, &UpdateItemRequest)` | `()` | Replace an existing item. Pass its current `code` to keep it: `None` makes Keez generate a new one |
| `patch(id, &PatchItemRequest)` | `()` | Partially update an item. Reads it first, because Keez requires its current unit. To change the unit, use `update` |

Items have no price of their own, so set the price on the invoice. Their VAT rate follows from the category. Keez removes Romanian accents when it saves an item name.

### Nomenclature: `client.nomenclature()`

| Method | Returns | Description |
|--------|---------|-------------|
| `measure_units()` | `Vec<MeasureUnitResponse>` | Get the measure units Keez currently has |
| `payment_types()` | `Vec<PaymentTypeResponse>` | Get the payment types Keez currently has |

Both return the ID, the Romanian and English names, and the UN/ECE code of each entry. `MeasureUnit` and `PaymentType` below are fixed copies of the IDs. Item categories have no endpoint.

### PaymentType

IDs follow the [Keez payment type nomenclature](https://app.keez.ro/help/api/data_payment_type.html). Any other ID is `PaymentType::Other(id)`.

| ID | Variant | Description |
|----|---------|-------------|
| `1` | `Cash` | Cash, with fiscal receipt |
| `2` | `Card` | Card, with fiscal receipt |
| `3` | `BankTransfer` | Bank transfer |
| `4` | `CashReceipt` | Cash, with a non-fiscal receipt (chitanță) |
| `5` | `CashOnDelivery` | Cash on delivery (ramburs) |
| `6` | `CardOnline` | Online payment processor (PayU, Netopia, euPlătesc) |
| `7` | `CardPlatforms` | Distribution and payment platform (eMAG) |
| `8` | `HolidayVoucherCard` | Holiday voucher, card |
| `9` | `HolidayVoucherTicket` | Holiday voucher, ticket |

### MeasureUnit

IDs follow the [Keez measure unit nomenclature](https://app.keez.ro/help/api/data_measure_unit.html). There is no ID 21. Keez returns IDs 28 to 31, but does not list them on that page. Any other ID is `MeasureUnit::Other(id)`.

| ID | Variant | Description |
|----|---------|-------------|
| `1` | `Piece` | Piece (bucată), the default |
| `2` | `ManMonth` | Man-month (lună om) |
| `3` | `Year` | Year |
| `4` | `Day` | Day |
| `5` | `Hour` | Hour |
| `6` | `Kilogram` | Kilogram |
| `7` | `Kilometer` | Kilometer |
| `8` | `KilowattHour` | Kilowatt-hour |
| `9` | `Kilowatt` | Kilowatt |
| `10` | `Meter` | Meter |
| `11` | `Liter` | Liter |
| `12` | `Minute` | Minute |
| `13` | `Month` | Month |
| `14` | `SquareMeter` | Square meter |
| `15` | `FluidOunce` | US fluid ounce |
| `16` | `Pair` | Pair |
| `17` | `Quarter` | Quarter of a year |
| `18` | `Tonne` | Tonne (metric) |
| `19` | `Week` | Week |
| `20` | `CubicMeter` | Cubic meter |
| `22` | `Box` | Box |
| `23` | `Page` | Page |
| `24` | `Roll` | Roll |
| `25` | `Sheet` | Sheet |
| `26` | `Drum` | Drum |
| `27` | `Set` | Set |
| `28` | `Word` | Word |
| `29` | `Gram` | Gram |
| `30` | `ThousandPieces` | Thousand pieces |
| `31` | `LinearMeter` | Linear meter |

### InvoiceStatus

| Variant | Keez status |
|---------|-------------|
| `Draft` | `Draft` |
| `Valid` | `Valid` |
| `Canceled` | `Canceled`. The Keez docs say `Cancelled`, but Keez returns and matches only `Canceled` |

The `status` of a response is a `String`. Compare it with `InvoiceStatus::as_str()`.

### ItemCategory

`ItemCategory` has a variant for each [Keez category code](https://app.keez.ro/help/api/item_categories.html): the code in upper camel case, without underscores. The category determines the VAT rate.

| Keez code | Variant |
|-----------|---------|
| `MISCSRV` | `Miscsrv` |
| `ITSRV` | `Itsrv` |
| `GOODS_NONFOOD` | `GoodsNonfood` |
| `SRV_W_VAT` | `SrvWVat` |
| `DISCOUNT_19` | `Discount19` |

Codes convert in both directions, with `ItemCategory::from("MISCSRV")` and `as_str()`. A code that the crate has no name for is `ItemCategory::Other(code)`.

### InvoiceFilterParams

| Field | Type | Description |
|-------|------|-------------|
| `offset` | `Option<u32>` | Position of the first record to return, starting at 0 |
| `count` | `Option<u32>` | Number of records to return, at least 1. Keez returns all of them by default |
| `status` | `Option<InvoiceStatus>` | Exact status |
| `from_date` | `Option<u32>` | Earliest invoice date, inclusive |
| `to_date` | `Option<u32>` | Latest invoice date, inclusive |
| `series` | `Option<String>` | Exact series |
| `partner_name` | `Option<String>` | Text the partner name must contain |
| `order` | `Vec<OrderBy<InvoiceOrderProperty>>` | Properties to sort by, the most significant one first: `Series`, `Number`, `DocumentDate`, `DueDate`, `CurrencyCode`, `Status`, `ClientName` or `PartnerName` |

### ItemFilterParams

| Field | Type | Description |
|-------|------|-------------|
| `offset` | `Option<u32>` | Position of the first record to return, starting at 0 |
| `count` | `Option<u32>` | Number of records to return, at least 1. Keez returns all of them by default |
| `name` | `Option<String>` | Exact name, as Keez stores it: without Romanian accents, e.g. `curatenie` for an item created as `curățenie` |
| `code` | `Option<String>` | Exact code |
| `category_external_id` | `Option<ItemCategory>` | Exact category |
| `currency_code` | `Option<String>` | Exact currency |
| `is_active` | `Option<bool>` | Active status |
| `order` | `Vec<OrderBy<ItemOrderProperty>>` | Properties to sort by, the most significant one first: `Name`, `Code`, `CurrencyCode`, `IsActive`, `LastPrice`, `CategoryExternalId` or `CategoryName` |

In both, conditions are combined with AND, and empty texts are left out. A text cannot contain the separate word "and", in any letter case: Keez splits the filter on it, documents no way to escape it, and silently drops the rest. Such a call fails with an `Error::Validation`. Filter by a part of the partner name without that word instead.

`records_count` of the returned page is the total number of matching records. Keez reports no total for items, so there it is only set when neither `offset` nor `count` is.

### Partner

The `partner` of an invoice is an `InvoicePartner`: either a `Partner` with the details below, or a [reference](#existing-partners) to a partner that already exists in Keez.

| Field | Type | Needed for | Description |
|-------|------|------------|-------------|
| `is_legal_person` | `bool` | Everyone | `true` for a company, `false` for an individual |
| `partner_name` | `String` | Everyone | Name of the company or individual |
| `identification_number` | `Option<String>` | Companies | CUI without `RO` for a Romanian company, CNP for an individual. For a foreign company, the number including its country code, e.g. `FR12345678901` |
| `tax_attribute` | `Option<String>` | See below | Companies only |
| `registration_number` | `Option<String>` | - | Companies only. Trade register number, e.g. `J20/1234/2022` |
| `country_code` | `Option<String>` | Everyone | ISO 3166 alpha-2 code, e.g. `RO` |
| `country_name` | `Option<String>` | Everyone | Country name |
| `county_code` | `Option<String>` | Romania | County code, e.g. `RO-B` |
| `county_name` | `Option<String>` | Romania | County name |
| `city_name` | `Option<String>` | Everyone | City name. For Bucharest, a sector, e.g. `Sector 1` |
| `address_details` | `Option<String>` | Individuals | Street address |
| `external_id` | `Option<String>` | - | Identifier of a partner that already exists in Keez |

Of these, the crate itself only checks `address_details`. Keez checks the rest.

Keez builds the fiscal code of a Romanian company as `tax_attribute` followed by `identification_number`, e.g. `RO12345678`:

| Company | `tax_attribute` |
|---------|-----------------|
| Romanian, VAT payer | `RO` |
| Romanian, not a VAT payer | `None` |
| Foreign, registered for VAT in the European Union | `EU` |
| Other foreign | Country code, e.g. `FR` |

```rust
use keez_invoicing::Partner;

let partner = Partner {
    is_legal_person: true,
    partner_name: "COMPANIE TEST".into(),
    tax_attribute: Some("RO".into()),
    identification_number: Some("12345678".into()),
    registration_number: Some("J20/1234/2022".into()),
    country_code: Some("RO".into()),
    country_name: Some("Romania".into()),
    county_code: Some("RO-B".into()),
    county_name: Some("Bucuresti".into()),
    city_name: Some("Sector 1".into()),
    address_details: Some("Str. Ion Ionescu 60".into()),
    ..Default::default()
};
```

When ANAF knows the CUI, Keez uses the company details registered there instead of the ones sent, including `tax_attribute`.

#### Existing partners

`InvoicePartner::existing("KEEZ_PARTNER_ID")` refers to a partner that already exists in Keez, without any other details. Keez rejects the invoice if it does not know the identifier. The API does not return partner identifiers.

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

`InvoiceRequestV2::new` takes the required fields.

```rust,no_run
use keez_invoicing::{
    Decimal, InvoiceLineItem, InvoiceRequestV2, MeasureUnit, Partner, PaymentType,
};

# async fn run(client: keez_invoicing::KeezClient) -> Result<(), keez_invoicing::Error> {
let invoice_id = client
    .invoices()
    .create(&InvoiceRequestV2::new(
        "INV",    // series
        20260101, // document date
        20260115, // due date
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

Line amounts are rounded to 2 decimals, half away from zero, and the totals of the invoice add up the rounded lines. Quantities, unit prices and percentages are sent as given.

Set the optional fields with struct update syntax, as in the examples below:

| Field | Description |
|-------|-------------|
| `number` | Invoice number. Defaults to the next number of the series, see [Avoiding duplicate invoices](#avoiding-duplicate-invoices) |
| `comments` | Comments shown on the invoice |
| `vat_on_collection` | Whether VAT is due on collection (TVA la încasare). `false` by default |
| `storno` | The invoice that this one reverses, see [Storno invoices](#storno-invoices) |
| `supplier_location` | Whether the place of supply is in Romania |
| `discount_type`, `discount_percent`, `discount_value_on_net` | Discount on the whole invoice, see [Discounts](#discounts) |
| `reference_currency_code`, `exchange_rate` | Second currency, see [Foreign currency invoices](#foreign-currency-invoices) |
| `net_amount_currency` and the other `*_currency` totals | Default to the totals of the lines |

`update` replaces the whole invoice. Without a `number` it keeps the current one, but without `storno` or `supplier_location` it clears them. Keez does not return `storno`, so set it again on every update of a storno invoice.

### Avoiding duplicate invoices

After a network error, you cannot tell whether Keez created the invoice, and repeating the call can create a second one. Set `number` to prevent this: Keez rejects a number that is already used in the series, so a repeated call fails with an `Error::Api` instead of creating a duplicate.

```rust,no_run
use keez_invoicing::InvoiceRequestV2;

# async fn run(client: keez_invoicing::KeezClient, invoice: InvoiceRequestV2) -> Result<(), keez_invoicing::Error> {
let invoice = InvoiceRequestV2 { number: Some(42), ..invoice };
client.invoices().create(&invoice).await?;
# Ok(())
# }
```

This also makes `retry_non_idempotent_requests` safe for creating invoices, although a retry can then fail even though the first attempt created the invoice. Find that invoice by its series and number.

Keez accepts any unused number, including one that leaves a gap, and continues the series from the highest one.

### Storno invoices

Set `storno` to the series, number and date of the reversed invoice, and make the quantities and amounts negative. Unit prices stay positive.

```rust,no_run
use keez_invoicing::{
    Decimal, InvoiceLineItem, InvoicePartner, InvoiceRequestV2, InvoiceStorno, PaymentType,
};

# async fn run(client: keez_invoicing::KeezClient) -> Result<(), keez_invoicing::Error> {
let storno = InvoiceRequestV2 {
    storno: Some(InvoiceStorno { series: "INV".into(), number: 10, date: 20260215 }),
    ..InvoiceRequestV2::new(
        "INV",
        20260328,
        20260328,
        "RON",
        PaymentType::BankTransfer,
        InvoicePartner::existing("KEEZ_PARTNER_ID"),
        vec![InvoiceLineItem {
            item_external_id: "KEEZ_ITEM_ID".into(),
            quantity: Decimal::from(-2),
            unit_price: Decimal::from(50),
            vat_percent: Decimal::from(21),
            original_net_amount: Decimal::from(-100),
            original_vat_amount: Decimal::from(-21),
            net_amount: Decimal::from(-100),
            vat_amount: Decimal::from(-21),
            gross_amount: Decimal::from(-121),
            ..Default::default()
        }],
    )
};
client.invoices().create(&storno).await?;
# Ok(())
# }
```

### Discounts

For a discount on some lines, set `discount_type` and the other `discount_*` fields on those lines only. The `original_*` amounts are before the discount, `net_amount`, `vat_amount` and `gross_amount` after it. A discount must be smaller than the line: Keez also rejects a full one.

For a discount on the whole invoice, also set `discount_type` on the invoice. Every line then needs the same discount settings as the invoice, along with its own discount values:

```rust
use keez_invoicing::{
    Decimal, DiscountType, InvoiceLineItem, InvoicePartner, InvoiceRequestV2, PaymentType,
};

// 10% off 30 RON + 21% VAT
let invoice = InvoiceRequestV2 {
    discount_type: Some(DiscountType::Percent),
    discount_percent: Some(Decimal::from(10)),
    ..InvoiceRequestV2::new(
        "INV",
        20260328,
        20260328,
        "RON",
        PaymentType::BankTransfer,
        InvoicePartner::existing("KEEZ_PARTNER_ID"),
        vec![InvoiceLineItem {
            item_external_id: "KEEZ_ITEM_ID".into(),
            quantity: Decimal::from(2),
            unit_price: Decimal::from(15),
            vat_percent: Decimal::from(21),
            original_net_amount: Decimal::from(30),
            original_vat_amount: Decimal::new(630, 2),
            net_amount: Decimal::from(27),
            vat_amount: Decimal::new(567, 2),
            gross_amount: Decimal::new(3267, 2),
            discount_type: Some(DiscountType::Percent),
            discount_percent: Some(Decimal::from(10)),
            discount_value_on_net: Some(true),
            discount_net_value: Some(Decimal::from(3)),
            discount_vat_value: Some(Decimal::new(63, 2)),
            discount_gross_value: Some(Decimal::new(363, 2)),
            ..Default::default()
        }],
    )
};
```

`discount_percent` is only needed for `DiscountType::Percent`. `discount_value_on_net` of the invoice defaults to the value that the discounted lines share.

### Foreign currency invoices

The plain amounts (`net_amount`, `gross_amount`, ...) are in `currency_code`. They are what Keez bills. The `*_currency` amounts (`net_amount_currency`, ...) are the same amounts in a second currency, `reference_currency_code`, linked by `exchange_rate`. Three setups are supported:

| Setup | `currency_code` | `reference_currency_code` | `exchange_rate` | Plain amounts | `*_currency` amounts |
|-------|-----------------|---------------------------|-----------------|---------------|----------------------|
| RON invoice priced in EUR | `RON` | `EUR` | RON per EUR | RON | EUR, required |
| EUR invoice, EUR amounts only | `EUR` | `None` | `None` | EUR | Not sent |
| EUR invoice with RON amounts | `EUR` | `RON` | RON per EUR | EUR | RON, required |

A RON invoice priced in EUR, for a partner in Romania:

```rust,no_run
use keez_invoicing::{Decimal, InvoiceLineItem, InvoiceRequestV2, Partner, PaymentType};

# async fn run(client: keez_invoicing::KeezClient, partner: Partner) -> Result<(), keez_invoicing::Error> {
// 100 EUR + 21% VAT, at 4.82 RON per EUR
let invoice = InvoiceRequestV2 {
    reference_currency_code: Some("EUR".into()),
    exchange_rate: Some(Decimal::new(482, 2)),
    ..InvoiceRequestV2::new(
        "INV",
        20260328,
        20260328,
        "RON",
        PaymentType::BankTransfer,
        partner,
        vec![InvoiceLineItem {
            item_external_id: "KEEZ_ITEM_ID".into(),
            quantity: Decimal::ONE,
            vat_percent: Decimal::from(21),
            // In RON
            unit_price: Decimal::from(482),
            original_net_amount: Decimal::from(482),
            original_vat_amount: Decimal::new(10122, 2),
            net_amount: Decimal::from(482),
            vat_amount: Decimal::new(10122, 2),
            gross_amount: Decimal::new(58322, 2),
            // In EUR
            unit_price_currency: Some(Decimal::from(100)),
            original_net_amount_currency: Some(Decimal::from(100)),
            original_vat_amount_currency: Some(Decimal::from(21)),
            net_amount_currency: Some(Decimal::from(100)),
            vat_amount_currency: Some(Decimal::from(21)),
            gross_amount_currency: Some(Decimal::from(121)),
            ..Default::default()
        }],
    )
};
client.invoices().create(&invoice).await?;
# Ok(())
# }
```

A EUR invoice with EUR amounts only, for a partner abroad:

```rust,no_run
use keez_invoicing::{Decimal, InvoiceLineItem, InvoiceRequestV2, Partner, PaymentType};

# async fn run(client: keez_invoicing::KeezClient, foreign_partner: Partner) -> Result<(), keez_invoicing::Error> {
let invoice = InvoiceRequestV2::new(
    "INV",
    20260328,
    20260328,
    "EUR",
    PaymentType::BankTransfer,
    foreign_partner,
    vec![InvoiceLineItem {
        item_external_id: "KEEZ_ITEM_ID".into(),
        quantity: Decimal::ONE,
        unit_price: Decimal::from(100),
        vat_percent: Decimal::from(21),
        original_net_amount: Decimal::from(100),
        original_vat_amount: Decimal::from(21),
        net_amount: Decimal::from(100),
        vat_amount: Decimal::from(21),
        gross_amount: Decimal::from(121),
        ..Default::default()
    }],
);
client.invoices().create(&invoice).await?;
# Ok(())
# }
```

Checked by keez-node on Keez staging, on the stored invoices and on their PDFs:

- **Without a `reference_currency_code`, Keez drops `exchange_rate` and the `*_currency` amounts** and bills the plain amounts in `currency_code`. An invoice in EUR with a `net_amount` of 482 and a `net_amount_currency` of 100 was issued for 482 EUR, not 100 EUR. The crate therefore rejects an invoice in a foreign currency that has an `exchange_rate` other than 1 or a `*_currency` amount other than 0, but no second currency: no `reference_currency_code`, or one equal to `currency_code`.
- For a EUR invoice with EUR amounts only, Keez adds the RON totals itself, at the BNR rate of the document date.
- Keez rejects an invoice in a foreign currency for a partner in Romania, and a RON invoice for a partner abroad. For a Romanian partner, use a RON invoice priced in EUR.

With two currencies, the crate also requires an `exchange_rate` above 0 and, on every line, the six `*_currency` amounts of the example. A line with excise needs `excise_amount_currency` too, and one with a discount all three `discount_*_currency` values. A RON invoice without a `reference_currency_code` is rejected if it has both an `exchange_rate` other than 1 and `*_currency` amounts on a line. Otherwise its `*_currency` amounts are left out, without an error.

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

### Iterating over large lists

`get_all` returns every record in one response when `count` is `None`, which can be very large on old accounts. `iterate` returns a [`Stream`](https://docs.rs/futures-core) that reads the list page by page instead, and requests a page only when its records are needed. To read the stream, add `futures-util`:

```bash
cargo add futures-util
```

```rust,no_run
use futures_util::TryStreamExt;
use keez_invoicing::{
    Direction, InvoiceFilterParams, InvoiceOrderProperty, InvoiceStatus, OrderBy,
};

# async fn run(client: keez_invoicing::KeezClient) -> Result<(), keez_invoicing::Error> {
let params = InvoiceFilterParams {
    status: Some(InvoiceStatus::Valid),
    order: vec![
        OrderBy { property: InvoiceOrderProperty::DocumentDate, direction: Direction::Desc },
        OrderBy { property: InvoiceOrderProperty::Series, direction: Direction::Asc },
        OrderBy { property: InvoiceOrderProperty::Number, direction: Direction::Asc },
    ],
    ..Default::default()
};
// 50 invoices per request; `None` reads 100
let mut invoices = std::pin::pin!(client.invoices().iterate(Some(&params), Some(50)));
while let Some(invoice) = invoices.try_next().await? {
    println!("{} {:?}", invoice.series, invoice.number);
}
# Ok(())
# }
```

- It takes the same filters as `get_all`, except `count`, which fails with an `Error::Validation`. `offset` is where to start.
- The stream ends after the first error.
- Keez does not document how it sorts records with equal values. End `order` with properties that together are unique, such as `Series` and `Number`, so that no record moves to another page.
- Pages are read by position, so records created or deleted in the meantime can make it skip or repeat some. Collect the stream before you delete records, or change what you filter or sort by.

### Invoice lifecycle

```rust,no_run
use keez_invoicing::SendInvoiceEmailParams;

# async fn run(client: keez_invoicing::KeezClient) -> Result<(), Box<dyn std::error::Error>> {
let invoices = client.invoices();

invoices.validate("INVOICE_ID").await?;
invoices.submit_efactura("INVOICE_ID").await?;

let pdf = invoices.download_pdf("INVOICE_ID").await?;
std::fs::write("invoice.pdf", pdf)?;

// With the file name sent by Keez, which can be missing. It never contains a folder.
let file = invoices.download_pdf_file("INVOICE_ID").await?;
std::fs::write(file.file_name.as_deref().unwrap_or("invoice.pdf"), &file.data)?;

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

## Errors

Every call, and building a client, can fail with an `Error`:

| Variant | Description |
|---------|-------------|
| `Error::Validation` | Invalid input, rejected before any request is sent. `problems` lists everything that is wrong, see [Input validation](#input-validation) |
| `Error::Auth` | No access token could be obtained, including a successful answer without a usable token |
| `Error::Api` | Keez rejected the request, or answered with something unusable, such as a PDF download that is not a PDF. Holds an `ApiError` |
| `Error::Network` | No complete response was received, e.g. because of a timeout or a lost connection |
| `Error::Decode` | Keez accepted the request, but its response could not be understood |

`error.status()` is the HTTP status, if there is one. `error.operation()` is the method that failed, and `error.problems()` lists the problems of an `Error::Validation`. `ApiError` has these fields:

| Field | Description |
|-------|-------------|
| `operation` | The method that failed, e.g. `invoices.create`. `items().patch` reads the item first, so it can also fail with `items.get_by_id` |
| `message` | What failed and why, with every reason that Keez gives |
| `status` | HTTP status. `None` if the request could not be sent |
| `code` | `Code` of the Keez error |
| `error_id` | `Id` of the Keez error. Quote it when you contact Keez support |
| `moment` | `Moment` of the Keez error, as Keez sent it |
| `details` | `errors` of the Keez error, each with an optional `code` and `message` |
| `response_body` | The whole body of the response, which can include invoice or partner details |

```rust,no_run
use keez_invoicing::{Error, InvoiceRequestV2};

# async fn run(client: keez_invoicing::KeezClient, invoice: InvoiceRequestV2) {
match client.invoices().create(&invoice).await {
    Ok(id) => println!("Created {id}"),
    Err(Error::Validation { problems, .. }) => eprintln!("Not sent: {problems:#?}"),
    Err(Error::Auth { message, .. }) => eprintln!("Authentication failed: {message}"),
    Err(Error::Api(error)) => {
        eprintln!("{error} (HTTP status {:?}, Keez error ID {:?})", error.status, error.error_id);
    }
    // The invoice may have been created
    Err(error @ Error::Network { .. }) => eprintln!("No complete response from Keez: {error}"),
    Err(error) => eprintln!("{error}"),
}
# }
```

### When a write may have been applied

Before you repeat a write, such as creating an invoice, check whether it went through after:

- an `Error::Network`
- an `Error::Api` with status 502, 503 or 504, which comes from a gateway in front of Keez
- an `Error::Decode`, or an `Error::Api` with a 2xx status: Keez accepted the request, but its answer was unusable, e.g. because it lacks the ID of what was created
- any error except an `Error::Validation`, if `retry_non_idempotent_requests` is on: the error is that of the last attempt, and an earlier one may have been applied

See also [Avoiding duplicate invoices](#avoiding-duplicate-invoices).

### Input validation

This input is rejected with an `Error::Validation`, without sending any request:

- **Client options:** `application_id`, `client_eid` or `secret` is blank, `client_eid` cannot be part of a URL (see IDs), `timeout` is zero, or `base_url` is not a usable URL.
- **IDs:** blank. Where the ID is part of the URL, also `.`, `..`, and IDs with a slash, backslash, tab or line break.
- **Email recipients:** `to`, or an entry of `cc` or `bcc`, has no `@`. Keez does not check them, and reports success even when there are none.
- **Filters:** `count` is 0, or a text contains the separate word "and".
- **Iterators:** `count` is set, or `page_size` is 0. Returned when the first record is read.
- **Item patches:** no field is set.
- **`invoices().create` and `invoices().update`:** the invoice breaks one of the [rules Keez documents](https://app.keez.ro/help/api/invoice_create.html):
  - `series`, `currency_code` or the `item_external_id` of a line is blank, or there are no lines
  - `series` contains spaces
  - a date is not a real day, or `due_date` is before `document_date`
  - the `series` of `storno` is blank
  - a partner reference has a blank `external_id`
  - an individual has neither `address_details`, which Keez requires even with a CNP, nor an `external_id`
  - `discount_percent` of a `Percent` discount is missing, or is 100 or more
  - `discount_net_value` of a line is not below its `original_net_amount`
  - a line does not have the `discount_type` of an invoice-wide discount, or the `discount_percent` of a `Percent` one
  - an exchange rate, a currency or a currency amount is missing or misplaced, see [Foreign currency invoices](#foreign-currency-invoices)

Other amounts are not checked: Keez decides whether to accept them.

## Upgrading from 0.1

Version 0.2.0 has breaking changes. One of them needs a check of your data, not only of your code.

**Review the foreign currency invoices that you created with 0.1.0** with an `exchange_rate` or `*_currency` amounts. Keez dropped both and billed the plain amounts in `currency_code`, although the documentation of 0.1.0 asked for RON amounts there. If they were RON figures, a 100 EUR invoice was issued as 482 EUR. This includes every single-item `InvoiceRequest` in a foreign currency, which always sent `*_currency` amounts. See [Foreign currency invoices](#foreign-currency-invoices).

Measure unit IDs need no review: 0.1.0 already used the Keez IDs.

Then change your code. The compiler does not report the rows marked with \*:

| If you use | Do this |
|------------|---------|
| `Error::Config` | Match `Error::Validation` |
| `Error::Api { .. }` | Match `Error::Api(e)` and read the fields of the `ApiError`, e.g. `e.status`. Timeouts and lost connections are now an `Error::Network` |
| `message` of an `Error::Api` \* | Do not compare it with a text from Keez. It now starts with what failed, e.g. `Failed to create item: `, and can include more reasons. Use `code` and `details` of the `ApiError` instead |
| `error.status()` \* | Do not take a status to mean that Keez rejected the request. It used to be `None` if Keez accepted the request but its answer was unusable, or if the connection was lost after the status had arrived. It is now that status, e.g. 201. See [When a write may have been applied](#when-a-write-may-have-been-applied) |
| `operation` of an error \* | Expect the name of the method, e.g. `invoices.create` instead of `create invoice` |
| `Error::Decode` for a bad token response \* | Expect an `Error::Auth` |
| `retry_delay` | Call `retry_base_delay`. It is now the longest random delay before the first retry, not a fixed one |
| Retries on HTTP 500 \* | Do not expect them. Keez uses this status for validation errors, so it is no longer retried |
| `InvoiceRequest` | Use `InvoiceRequestV2` with one line. The dates are required; they used to default to today |
| `InvoiceRequest` without a `quantity` \* | Set the `quantity` of the line to 1. It used to default to 1, but `InvoiceLineItem::default()` has 0, which the crate does not reject |
| `invoices().create(invoice)` | Pass a reference: `create(&invoice)` |
| `InvoiceRequestV2 { .. }` with every field | Start from `InvoiceRequestV2::new`, and set the optional fields with struct update syntax |
| `partner: Partner { .. }` | `partner` is an `InvoicePartner`: add `.into()` to the `Partner`. `InvoiceRequestV2::new` converts it itself |
| `Partner`, `InvoiceFilterParams` or `ItemFilterParams` with every field | Add `..Default::default()`, because they have new fields |
| `exchange_rate` or `*_currency` amounts \* | Change these invoices as described in [Changing foreign currency invoices](#changing-foreign-currency-invoices) |
| `net_amount`, `vat_amount` and `gross_amount` of a fetched invoice \* | Check `currency_code` before you add them up. They are in the currency of the invoice, although the documentation of 0.1.0 said RON |
| `InvoiceFilterParams.status` | Pass an `InvoiceStatus`. `Cancelled` is `InvoiceStatus::Canceled` |
| `"Cancelled"` in the `status` of a response \* | Compare with `"Canceled"`, which is what Keez returns |
| `PaymentType::MealVoucher` | Use another payment type: Keez does not have this one |
| `MeasureUnit::Ton` | Use `MeasureUnit::Tonne` |
| `MeasureUnit::Other(28)` to `Other(31)` \* | Use `Word`, `Gram`, `ThousandPieces` and `LinearMeter`. These IDs are no longer read as `Other` |
| `category_external_id` | It is an `ItemCategory`, in requests and in `ItemResponse`: use a variant such as `ItemCategory::Miscsrv`. A code still converts with `.into()` |
| `PatchItemRequest.measure_unit_id` | Remove it: Keez ignored it. Change the unit with `items().update` |
| `UpdateItemRequest` | It is its own type, no longer a `CreateItemRequest`, and has no `Default`. `is_active` is a required `bool`, and every other field has to be written out. Pass the current `code` to keep it |
| `ItemFilterParams.name` \* | Pass the exact name, without Romanian accents. It used to match any name containing the text |
| `items().create` without an ID in the answer \* | Expect an `Error::Api` instead of an `Error::Decode` |
| `download_pdf` \* | Expect an `Error::Api` when Keez answers with something other than a PDF. 0.1.0 returned those bytes |
| Invalid input \* | Expect an `Error::Validation`: invalid IDs, recipients, filters, invoices and client options are rejected before a request is sent. See [Input validation](#input-validation) |

[CHANGELOG.md](https://github.com/TPN-Labs/keez-rust/blob/main/CHANGELOG.md) has the complete list, with the pull request of each change.

### Changing foreign currency invoices

0.1.0 asked for RON in the plain amounts, and for the currency of the invoice in the `*_currency` amounts. The crate now rejects that. For an invoice in EUR:

- **Partner in Romania:** set `currency_code` to `RON` and `reference_currency_code` to `EUR`. Keep the `exchange_rate` and the amounts, with `unit_price` in RON and all the `*_currency` amounts on every line.
- **Partner abroad:** move the EUR amounts to the plain fields, including `unit_price`, and leave out `exchange_rate` and the `*_currency` amounts.

**Do not only set `reference_currency_code` to `RON`.** The crate accepts that, because it cannot see that the plain amounts are still in RON, and an invoice for 100 EUR is billed as 482 EUR.

If your plain amounts already were in `currency_code`, see [Foreign currency invoices](#foreign-currency-invoices) for the fields to set.

## Differences from keez-node

Version 0.2.0 corresponds to keez-node 2.0.0. What still differs:

- **Methods** are only in the sub-clients. The flat methods (`createInvoice`) have no equivalent.
- **Environments:** there is no `setLive`. Use one client per environment.
- **Logging** uses `tracing` instead of a logger option.
- **Canceling** a call is dropping its future, instead of an `AbortSignal`.
- **Amounts** are `Decimal`s, and dates are `u32`s. Strings and date types are not accepted as dates.
- **Invoices** always have lines: there is no single-item `InvoiceRequest`.
- **`Partner`** is a single struct for companies and individuals.
- **Field names** are Keez's own: `comments` and `item_description`, which are `notes` and `description` in keez-node.
- **Unknown fields** of a response are dropped, while keez-node returns them.
- **`Error::Decode`** is separate from `Error::Api`; keez-node reports both as a `KeezApiError`. The cause of an `Error::Network` is a `reqwest::Error`, instead of an `originalError` object.

Some changes of keez-node 2.0.0 are not in the changelog of this crate, because 0.1.0 already worked that way: measure unit IDs, the names of the item fields, filters that Keez applies, invoice totals, optional response fields, and no API secret in errors or `Debug` output. Others only concern the npm package, its types or its repository.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The tests run against a local mock server and need no Keez account. `cargo test` also compiles the examples in this README.

### Staging tests

A contract suite checks that Keez staging still answers the way the crate expects. It needs `KEEZ_STAGING_APP_ID`, `KEEZ_STAGING_CLIENT_EID` and `KEEZ_STAGING_SECRET` in the environment:

```bash
cargo test --test staging -- --ignored --test-threads=1
```

It creates an item and a few invoices, then deactivates, cancels or deletes them. It fails when the fields of an answer differ from `tests/fixtures/staging`, or when Keez starts accepting an invoice that the crate rejects on purpose. It only sends an email if `KEEZ_STAGING_EMAIL_TO` is set, to that address. CI does not run it, so that the credentials do not have to be stored as repository secrets: run it before each release.

### Releasing

1. In [CHANGELOG.md](https://github.com/TPN-Labs/keez-rust/blob/main/CHANGELOG.md), rename "Unreleased" to the new version with its date, add a new empty "Unreleased" above it, and update the links at the end.
2. Set `version` in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and merge both.
3. Create a GitHub release tagged `v<version>`.

The crate is published to crates.io by CI, using the `CARGO_REGISTRY_TOKEN` repository secret.

## Contributing

Contributions, issues and feature requests are welcome! Pull request titles must follow [Conventional Commits](https://www.conventionalcommits.org).

## License

Copyright 2026 [TPN LABS](https://tpn-labs.com) - All rights reserved. This project is [BSD-3-Clause](LICENSE) licensed.
