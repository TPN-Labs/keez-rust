# Changelog

Format based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Add user-visible changes under "Unreleased", and
rename that section to the new version when releasing.

## [Unreleased]

## [0.2.1] - 2026-12-23

### Fixed

- `invoices().get_all` and `invoices().iterate` failed with an `Error::Decode` when no invoice matched the filter. They now
  return an empty page and an empty stream ([#14](https://github.com/TPN-Labs/keez-rust/pull/14)).
- A `count` of 0 in `InvoiceFilterParams` or `ItemFilterParams` is an `Error::Validation`. Keez ignores it and returned
  every item, and the answer for invoices could not be read ([#14](https://github.com/TPN-Labs/keez-rust/pull/14)).

## [0.2.0] - 2026-12-23

This version has breaking changes, and one of them needs a check of your data as well as of your code: review the foreign
currency invoices that you created with 0.1.0. Read [Upgrading from 0.1](README.md#upgrading-from-01) before you upgrade.
The version corresponds to [keez-node 2.0.0](https://github.com/TPN-Labs/keez-node/blob/main/CHANGELOG.md).

### Breaking changes

- An invoice in a foreign currency with an `exchange_rate` other than 1 or `*_currency` amounts, but without a
  `reference_currency_code` that names a second currency, is rejected. Keez dropped the rate and those amounts and billed
  the plain amounts in the foreign currency, so 482 RON sent next to 100 EUR was issued as 482 EUR. A RON invoice with both
  a rate and `*_currency` amounts needs a `reference_currency_code` too
  ([#10](https://github.com/TPN-Labs/keez-rust/pull/10)).
- An invoice with two currencies is rejected if it lacks a positive `exchange_rate` or a required `*_currency` amount
  ([#10](https://github.com/TPN-Labs/keez-rust/pull/10)).
- The single-item `InvoiceRequest` is removed. `invoices().create` takes an `&InvoiceRequestV2`, where the dates and the
  quantity no longer default to today and 1 ([#5](https://github.com/TPN-Labs/keez-rust/pull/5)).
- `InvoiceRequestV2::partner` is an `InvoicePartner`. Use `.into()` on a `Partner`
  ([#5](https://github.com/TPN-Labs/keez-rust/pull/5)).
- `InvoiceRequestV2` and `Partner` have new fields ([#5](https://github.com/TPN-Labs/keez-rust/pull/5),
  [#10](https://github.com/TPN-Labs/keez-rust/pull/10)), and so do `InvoiceFilterParams` and `ItemFilterParams`
  ([#7](https://github.com/TPN-Labs/keez-rust/pull/7)). Build invoices with `InvoiceRequestV2::new`, and the others with
  `..Default::default()`.
- `Error::Config` is replaced by `Error::Validation`, and `Error::Api` holds an `ApiError`. A missing or incomplete answer
  is an `Error::Network` instead of an `Error::Api`. `Error::Decode` has the new fields `message` and `status`
  ([#4](https://github.com/TPN-Labs/keez-rust/pull/4)).
- The `message` of an `Error::Api` starts with what failed, e.g. `Failed to create item: `. It used to be only the text from
  Keez ([#4](https://github.com/TPN-Labs/keez-rust/pull/4)).
- `Error::status` also returns the HTTP status if Keez accepted the request but its answer was unusable, or if the
  connection was lost after the status had arrived. It used to be `None`
  ([#4](https://github.com/TPN-Labs/keez-rust/pull/4)).
- The `operation` of an error is the name of the method, e.g. `invoices.create` instead of `create invoice`
  ([#4](https://github.com/TPN-Labs/keez-rust/pull/4)).
- An unusable token response is an `Error::Auth` instead of an `Error::Decode`
  ([#4](https://github.com/TPN-Labs/keez-rust/pull/4)).
- Invalid input is rejected before a request is sent: client options and IDs, including IDs that could redirect a request to
  another resource ([#4](https://github.com/TPN-Labs/keez-rust/pull/4)), invoices
  ([#5](https://github.com/TPN-Labs/keez-rust/pull/5)), filters with the separate word "and"
  ([#7](https://github.com/TPN-Labs/keez-rust/pull/7)), item patches without changes
  ([#8](https://github.com/TPN-Labs/keez-rust/pull/8)) and email recipients
  ([#9](https://github.com/TPN-Labs/keez-rust/pull/9)).
- `KeezClientBuilder::retry_delay` is renamed to `retry_base_delay`. It is the longest random delay before the first retry,
  not a fixed one ([#6](https://github.com/TPN-Labs/keez-rust/pull/6)).
- HTTP 500 responses are no longer retried, because Keez uses them for validation errors
  ([#6](https://github.com/TPN-Labs/keez-rust/pull/6)).
- `InvoiceFilterParams::status` is an `InvoiceStatus` instead of a `String`
  ([#7](https://github.com/TPN-Labs/keez-rust/pull/7)).
- `ItemFilterParams::name` matches the exact name. It used to match any name containing the text
  ([#7](https://github.com/TPN-Labs/keez-rust/pull/7)).
- `category_external_id` is an `ItemCategory` instead of a `String`, in the item requests and in `ItemResponse`
  ([#8](https://github.com/TPN-Labs/keez-rust/pull/8)).
- `UpdateItemRequest` is its own type, without `Default`. `is_active` is required, and `code` has to be written out
  ([#8](https://github.com/TPN-Labs/keez-rust/pull/8)).
- `PatchItemRequest::measure_unit_id` is removed. Keez ignores it, and only changes the unit on a full update
  ([#8](https://github.com/TPN-Labs/keez-rust/pull/8)).
- `items().create` returns an `Error::Api` instead of an `Error::Decode` if Keez accepts the item but does not return its ID
  ([#8](https://github.com/TPN-Labs/keez-rust/pull/8)).
- `PaymentType::MealVoucher` is removed; Keez has no such payment type. ID 10 is read as `PaymentType::Other(10)`
  ([#3](https://github.com/TPN-Labs/keez-rust/pull/3)).
- `MeasureUnit::Ton` is renamed to `MeasureUnit::Tonne` ([#3](https://github.com/TPN-Labs/keez-rust/pull/3)).
- `invoices().download_pdf` returns an `Error::Api` when Keez answers with something other than a PDF. It used to return
  those bytes ([#9](https://github.com/TPN-Labs/keez-rust/pull/9)).

### Added

- `reference_currency_code` and the `*_currency` totals on `InvoiceRequestV2`, for invoices with two currencies
  ([#10](https://github.com/TPN-Labs/keez-rust/pull/10)).
- `storno`, `supplier_location` and invoice-wide discounts on `InvoiceRequestV2`, and `InvoiceRequestV2::new`
  ([#5](https://github.com/TPN-Labs/keez-rust/pull/5)).
- `InvoicePartner::existing` and `Partner::external_id`, for partners that already exist in Keez
  ([#5](https://github.com/TPN-Labs/keez-rust/pull/5)).
- `invoices().iterate` and `items().iterate` read lists page by page ([#7](https://github.com/TPN-Labs/keez-rust/pull/7)).
- `order` on both filter structs, and `category_external_id` and `currency_code` on `ItemFilterParams`
  ([#7](https://github.com/TPN-Labs/keez-rust/pull/7)).
- `items().create_with_id`, and `ItemResponse::category_name` ([#8](https://github.com/TPN-Labs/keez-rust/pull/8)).
- `client.nomenclature()`, with `measure_units` and `payment_types` ([#8](https://github.com/TPN-Labs/keez-rust/pull/8)).
- `invoices().download_pdf_file` returns the PDF with its file name and content type
  ([#9](https://github.com/TPN-Labs/keez-rust/pull/9)).
- `ItemCategory`, `InvoiceStatus`, and the measure units `Word`, `Gram`, `ThousandPieces` and `LinearMeter`, whose IDs were
  read as `MeasureUnit::Other` ([#3](https://github.com/TPN-Labs/keez-rust/pull/3)).
- `KeezClientBuilder::timeout` and `KeezClientBuilder::retry_max_delay`
  ([#6](https://github.com/TPN-Labs/keez-rust/pull/6)).
- The Keez error fields on `ApiError`, and `Error::operation` and `Error::problems`
  ([#4](https://github.com/TPN-Labs/keez-rust/pull/4)).
- The invoice fields that were dropped when reading: the amounts in the reference currency, the amount still to be paid,
  the local excise amount, the discount settings of a line and the storno reference
  ([#12](https://github.com/TPN-Labs/keez-rust/pull/12)), and `supplier_location`, `discount_type` and `discount_percent`
  ([#5](https://github.com/TPN-Labs/keez-rust/pull/5)).

### Changed

- Retries use a random delay with an upper limit, and respect `Retry-After` on HTTP 429 and 503
  ([#6](https://github.com/TPN-Labs/keez-rust/pull/6)).
- The warning for a retry has a `reason` ([#6](https://github.com/TPN-Labs/keez-rust/pull/6)).
- Line amounts are rounded to 2 decimals, half away from zero, and the invoice totals add up the rounded lines
  ([#5](https://github.com/TPN-Labs/keez-rust/pull/5)).
- `*_currency` amounts are only sent on invoices with two currencies, and `unit_price_currency` no longer defaults to
  `unit_price` on RON invoices ([#5](https://github.com/TPN-Labs/keez-rust/pull/5),
  [#10](https://github.com/TPN-Labs/keez-rust/pull/10)).
- The invoice's `discount_value_on_net` defaults to the value shared by the lines with a `discount_type`. A line that leaves
  it out now counts as different from one that sets it ([#5](https://github.com/TPN-Labs/keez-rust/pull/5)).
- Item pages have `first` and `last`, and also `records_count` when neither `offset` nor `count` is given
  ([#7](https://github.com/TPN-Labs/keez-rust/pull/7)).
- Empty filter values are left out ([#7](https://github.com/TPN-Labs/keez-rust/pull/7)).
- Calls that wait for a token request that fails share its error, instead of each repeating the request
  ([#11](https://github.com/TPN-Labs/keez-rust/pull/11)).

### Fixed

- `items().patch` sends the current unit of the item, which it reads first. Keez rejected patches without a unit
  ([#8](https://github.com/TPN-Labs/keez-rust/pull/8)).
- The token request is retried on transient failures, and its response is checked
  ([#11](https://github.com/TPN-Labs/keez-rust/pull/11)).
- A call that gets an HTTP 401 is repeated once with a new token ([#11](https://github.com/TPN-Labs/keez-rust/pull/11)).
- A token that lives for 5 minutes or less is reused, instead of being requested for every call
  ([#11](https://github.com/TPN-Labs/keez-rust/pull/11)).
- Error messages include every reason that Keez gives ([#4](https://github.com/TPN-Labs/keez-rust/pull/4)).
- The error for an unreadable token response no longer includes the JSON error, which could quote the token
  ([#4](https://github.com/TPN-Labs/keez-rust/pull/4)).
- The documentation says that plain amounts are in the currency of the invoice, not in RON, and that a canceled invoice has
  the status `Canceled`, not `Cancelled` ([#12](https://github.com/TPN-Labs/keez-rust/pull/12)).

## [0.1.0] - 2026-12-22

First release ([#1](https://github.com/TPN-Labs/keez-rust/pull/1)).

[Unreleased]: https://github.com/TPN-Labs/keez-rust/compare/v0.2.1...HEAD
[0.2.1]: https://github.com/TPN-Labs/keez-rust/compare/1d7788e...v0.2.1
[0.2.0]: https://github.com/TPN-Labs/keez-rust/compare/b16fe63...1d7788e
[0.1.0]: https://github.com/TPN-Labs/keez-rust/commit/b16fe63909532c75f5508b54eacb48305cb03aa1
