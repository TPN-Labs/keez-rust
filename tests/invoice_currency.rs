//! What Keez staging does with an invoice in a foreign currency, as observed by keez-node on the
//! stored invoice and on its PDF:
//!
//! - The plain amounts are in `currencyCode`, and are the totals of the invoice.
//! - The `*Currency` amounts are in `referenceCurrencyCode`.
//! - Without a `referenceCurrencyCode`, Keez drops `exchangeRate` and the `*Currency` amounts, and
//!   bills the plain amounts in `currencyCode`: 482 RON sent next to 100 EUR became an invoice of
//!   482 EUR.

mod common;

use common::*;
use keez_invoicing::{Decimal, DiscountType, InvoiceLineItem, InvoiceRequestV2};
use rust_decimal::dec;
use serde_json::Value;

const EXPLANATION: &str = "Plain amounts (net_amount, ...) are in currency_code and *_currency \
     amounts in reference_currency_code. If all amounts are in one currency, leave out \
     reference_currency_code, exchange_rate and the *_currency amounts";

const UNNAMED_CURRENCY: &str = "reference_currency_code is required when a RON invoice has an \
     exchange_rate and *_currency amounts. Set it to the currency of those amounts, e.g. 'EUR'";

const NO_REFERENCE: &str = "reference_currency_code is required when an invoice in EUR has an \
     exchange_rate or *_currency amounts: without it Keez drops them and bills the plain amounts \
     (net_amount, ...) in EUR. For amounts in EUR only, leave out exchange_rate and the \
     *_currency amounts. For two sets of amounts, set reference_currency_code to the other \
     currency: the plain amounts are in currency_code and the *_currency amounts in \
     reference_currency_code";

const SAME_REFERENCE: &str = "reference_currency_code must differ from currency_code when an \
     invoice in EUR has an exchange_rate other than 1 or *_currency amounts: Keez bills the plain \
     amounts (net_amount, ...) in EUR. For amounts in EUR only, leave out exchange_rate and the \
     *_currency amounts. For two sets of amounts, set reference_currency_code to the other \
     currency: the plain amounts are in currency_code and the *_currency amounts in \
     reference_currency_code";

fn missing(field: &str) -> String {
    format!("{field} is required when the invoice involves a currency other than RON")
}

fn missing_explained(field: &str) -> String {
    format!("{}. {EXPLANATION}", missing(field))
}

/// 482 RON next to 100 EUR, without VAT.
fn priced_in_eur() -> InvoiceLineItem {
    InvoiceLineItem {
        unit_price: dec!(482),
        vat_percent: dec!(0),
        original_net_amount: dec!(482),
        original_vat_amount: dec!(0),
        net_amount: dec!(482),
        vat_amount: dec!(0),
        gross_amount: dec!(482),
        unit_price_currency: Some(dec!(100)),
        original_net_amount_currency: Some(dec!(100)),
        original_vat_amount_currency: Some(dec!(0)),
        net_amount_currency: Some(dec!(100)),
        vat_amount_currency: Some(dec!(0)),
        gross_amount_currency: Some(dec!(100)),
        ..line()
    }
}

/// [`line`] with every required `*_currency` field, and 482 RON for its 100 EUR.
fn with_ron_amounts() -> InvoiceLineItem {
    InvoiceLineItem {
        unit_price_currency: Some(dec!(482)),
        original_net_amount_currency: Some(dec!(482)),
        original_vat_amount_currency: Some(dec!(101.22)),
        net_amount_currency: Some(dec!(482)),
        vat_amount_currency: Some(dec!(101.22)),
        gross_amount_currency: Some(dec!(583.22)),
        ..line()
    }
}

/// [`priced_in_eur`] with a discount of 48.2 RON, and no discount in EUR.
fn discounted() -> InvoiceLineItem {
    InvoiceLineItem {
        discount_type: Some(DiscountType::Value),
        discount_net_value: Some(dec!(48.2)),
        discount_vat_value: Some(dec!(0)),
        discount_gross_value: Some(dec!(48.2)),
        ..priced_in_eur()
    }
}

/// [`discounted`], also in EUR.
fn discounted_in_eur() -> InvoiceLineItem {
    InvoiceLineItem {
        discount_net_value_currency: Some(dec!(10)),
        discount_vat_value_currency: Some(dec!(0)),
        discount_gross_value_currency: Some(dec!(10)),
        ..discounted()
    }
}

/// A RON invoice priced in EUR.
fn ron_priced_in_eur(items: Vec<InvoiceLineItem>) -> InvoiceRequestV2 {
    InvoiceRequestV2 {
        reference_currency_code: Some("EUR".into()),
        exchange_rate: Some(dec!(4.82)),
        ..invoice(items)
    }
}

/// An invoice in EUR without a reference currency or a rate.
fn in_eur(items: Vec<InvoiceLineItem>) -> InvoiceRequestV2 {
    InvoiceRequestV2 {
        currency_code: "EUR".into(),
        ..invoice(items)
    }
}

/// Every `*Currency` field in the body, on the header or on a line.
fn currency_keys(body: &Value) -> Vec<&str> {
    std::iter::once(body)
        .chain(body["invoiceDetails"].as_array().unwrap())
        .flat_map(|object| object.as_object().unwrap().keys())
        .map(String::as_str)
        .filter(|key| key.ends_with("Currency"))
        .collect()
}

/// Asserts that `object` has these numbers.
fn assert_numbers(object: &Value, expected: &[(&str, f64)]) {
    for (key, number) in expected {
        assert_eq!(object[key].as_f64(), Some(*number), "{key}");
    }
}

/// Two sets of amounts: a RON invoice priced in EUR.
mod two_currencies {
    use super::*;

    type Change = fn(&mut InvoiceLineItem);

    #[tokio::test]
    async fn sends_the_line_amounts_and_totals_them_on_the_header() {
        let of = |amount: Decimal| InvoiceLineItem {
            net_amount_currency: Some(amount),
            gross_amount_currency: Some(amount),
            ..priced_in_eur()
        };
        let body = sent(&ron_priced_in_eur(vec![of(dec!(0.1)), of(dec!(0.2))])).await;

        assert_eq!(body["currencyCode"], "RON");
        assert_eq!(body["referenceCurrencyCode"], "EUR");
        assert_numbers(
            &body,
            &[
                ("exchangeRate", 4.82),
                // The plain totals are there as well.
                ("netAmount", 964.0),
                ("grossAmount", 964.0),
                ("originalNetAmountCurrency", 200.0),
                ("originalVatAmountCurrency", 0.0),
                ("netAmountCurrency", 0.3),
                ("vatAmountCurrency", 0.0),
                ("grossAmountCurrency", 0.3),
                ("exciseAmountCurrency", 0.0),
            ],
        );
        assert_numbers(
            &body["invoiceDetails"][1],
            &[
                ("unitPrice", 482.0),
                ("unitPriceCurrency", 100.0),
                ("originalNetAmountCurrency", 100.0),
                ("originalVatAmountCurrency", 0.0),
                ("netAmountCurrency", 0.2),
                ("vatAmountCurrency", 0.0),
                ("grossAmountCurrency", 0.2),
                ("exciseAmountCurrency", 0.0),
            ],
        );
    }

    /// The plain amounts are the ones in `currency_code` here too.
    #[tokio::test]
    async fn sends_ron_amounts_next_to_the_amounts_of_a_eur_invoice() {
        let request = InvoiceRequestV2 {
            reference_currency_code: Some("RON".into()),
            exchange_rate: Some(dec!(4.82)),
            ..in_eur(vec![with_ron_amounts()])
        };
        let body = sent(&request).await;

        assert_eq!(body["currencyCode"], "EUR");
        assert_eq!(body["referenceCurrencyCode"], "RON");
        let amounts = [
            ("netAmount", 100.0),
            ("grossAmount", 121.0),
            ("netAmountCurrency", 482.0),
            ("grossAmountCurrency", 583.22),
        ];
        assert_numbers(&body, &amounts);
        assert_numbers(&body, &[("exchangeRate", 4.82)]);
        assert_numbers(&body["invoiceDetails"][0], &amounts);
        assert_numbers(
            &body["invoiceDetails"][0],
            &[("unitPrice", 100.0), ("unitPriceCurrency", 482.0)],
        );
    }

    #[tokio::test]
    async fn header_overrides_win_over_the_totals_of_the_lines() {
        let request = InvoiceRequestV2 {
            gross_amount_currency: Some(dec!(100.01)),
            ..ron_priced_in_eur(vec![priced_in_eur()])
        };
        assert_numbers(
            &sent(&request).await,
            &[
                ("grossAmountCurrency", 100.01),
                ("netAmountCurrency", 100.0),
            ],
        );

        // Each goes to its own field, rounded like the amounts of the lines. The discount
        // values are sent although no line has one.
        let request = InvoiceRequestV2 {
            original_net_amount_currency: Some(dec!(1.005)),
            original_vat_amount_currency: Some(dec!(2)),
            net_amount_currency: Some(dec!(3)),
            vat_amount_currency: Some(dec!(4)),
            gross_amount_currency: Some(dec!(5)),
            excise_amount_currency: Some(dec!(6)),
            discount_net_value_currency: Some(dec!(7)),
            discount_gross_value_currency: Some(dec!(8)),
            discount_vat_value_currency: Some(dec!(9)),
            ..ron_priced_in_eur(vec![priced_in_eur()])
        };
        assert_numbers(
            &sent(&request).await,
            &[
                ("originalNetAmountCurrency", 1.01),
                ("originalVatAmountCurrency", 2.0),
                ("netAmountCurrency", 3.0),
                ("vatAmountCurrency", 4.0),
                ("grossAmountCurrency", 5.0),
                ("exciseAmountCurrency", 6.0),
                ("discountNetValueCurrency", 7.0),
                ("discountGrossValueCurrency", 8.0),
                ("discountVatValueCurrency", 9.0),
            ],
        );
    }

    #[tokio::test]
    async fn sends_the_discount_amounts() {
        let request = ron_priced_in_eur(vec![discounted_in_eur(), priced_in_eur()]);
        let body = sent(&request).await;
        let amounts = [
            ("discountNetValueCurrency", 10.0),
            ("discountVatValueCurrency", 0.0),
            ("discountGrossValueCurrency", 10.0),
        ];
        assert_numbers(&body, &amounts);
        assert_numbers(&body["invoiceDetails"][0], &amounts);
        for (key, _) in amounts {
            assert!(body["invoiceDetails"][1].get(key).is_none(), "{key}");
        }

        let request = InvoiceRequestV2 {
            discount_net_value_currency: Some(dec!(10.01)),
            ..request
        };
        assert_numbers(
            &sent(&request).await,
            &[
                ("discountNetValueCurrency", 10.01),
                ("discountVatValueCurrency", 0.0),
                ("discountGrossValueCurrency", 10.0),
            ],
        );
    }

    #[tokio::test]
    async fn sends_no_discount_amounts_without_a_discount() {
        let body = sent(&ron_priced_in_eur(vec![priced_in_eur()])).await;
        for key in currency_keys(&body) {
            assert!(!key.starts_with("discount"), "{key}");
        }
    }

    #[tokio::test]
    async fn a_discount_needs_its_amounts_in_both_currencies() {
        assert_problems(
            &ron_priced_in_eur(vec![discounted()]),
            &[
                &missing_explained("items[0].discount_net_value_currency"),
                &missing("items[0].discount_gross_value_currency"),
                &missing("items[0].discount_vat_value_currency"),
            ],
        )
        .await;

        let cases: [(&str, Change); 3] = [
            ("discount_net_value", |line| {
                line.discount_net_value_currency = None
            }),
            ("discount_gross_value", |line| {
                line.discount_gross_value_currency = None
            }),
            ("discount_vat_value", |line| {
                line.discount_vat_value_currency = None
            }),
        ];
        for (field, clear) in cases {
            // Even without a discount amount in RON.
            let mut line = InvoiceLineItem {
                discount_type: Some(DiscountType::Percent),
                discount_percent: Some(dec!(10)),
                discount_net_value_currency: Some(dec!(0)),
                discount_gross_value_currency: Some(dec!(0)),
                discount_vat_value_currency: Some(dec!(0)),
                ..priced_in_eur()
            };
            clear(&mut line);
            let problem = missing_explained(&format!("items[0].{field}_currency"));
            assert_problems(&ron_priced_in_eur(vec![line]), &[&problem]).await;
        }
    }

    #[tokio::test]
    async fn a_discount_value_needs_its_counterpart_even_without_a_discount_type() {
        let cases: [(&str, Change); 6] = [
            ("discount_net_value_currency", |line| {
                line.discount_net_value = Some(dec!(1))
            }),
            ("discount_gross_value_currency", |line| {
                line.discount_gross_value = Some(dec!(1))
            }),
            ("discount_vat_value_currency", |line| {
                line.discount_vat_value = Some(dec!(1))
            }),
            ("discount_net_value", |line| {
                line.discount_net_value_currency = Some(dec!(1))
            }),
            ("discount_gross_value", |line| {
                line.discount_gross_value_currency = Some(dec!(1))
            }),
            ("discount_vat_value", |line| {
                line.discount_vat_value_currency = Some(dec!(1))
            }),
        ];
        for (field, set) in cases {
            let mut line = priced_in_eur();
            set(&mut line);
            let problem = missing_explained(&format!("items[0].{field}"));
            assert_problems(&ron_priced_in_eur(vec![line]), &[&problem]).await;
        }

        // Zeros say nothing.
        let zeros = InvoiceLineItem {
            discount_net_value: Some(dec!(0)),
            discount_gross_value_currency: Some(dec!(0)),
            ..priced_in_eur()
        };
        sent(&ron_priced_in_eur(vec![zeros])).await;
    }

    #[tokio::test]
    async fn excise_is_needed_in_both_currencies() {
        let mut line = InvoiceLineItem {
            excise_amount: dec!(48.2),
            ..priced_in_eur()
        };
        assert_problems(
            &ron_priced_in_eur(vec![line.clone()]),
            &[&missing_explained("items[0].excise_amount_currency")],
        )
        .await;

        line.excise_amount_currency = Some(dec!(10));
        let body = sent(&ron_priced_in_eur(vec![line])).await;
        assert_numbers(&body, &[("exciseAmountCurrency", 10.0)]);
        assert_numbers(
            &body["invoiceDetails"][0],
            &[("exciseAmountCurrency", 10.0)],
        );
    }

    #[tokio::test]
    async fn amounts_are_rounded_so_that_the_header_matches_the_lines() {
        let unrounded = InvoiceLineItem {
            vat_amount_currency: Some(dec!(2.0979)),
            ..priced_in_eur()
        };
        let request = ron_priced_in_eur(vec![unrounded.clone(), unrounded.clone(), unrounded]);
        let body = sent(&request).await;
        assert_numbers(&body["invoiceDetails"][0], &[("vatAmountCurrency", 2.1)]);
        // Not 6.29, the rounded sum.
        assert_numbers(&body, &[("vatAmountCurrency", 6.3)]);
    }

    #[tokio::test]
    async fn every_amount_is_rounded_half_away_from_zero_but_not_the_unit_price() {
        for (amount, rounded) in [(dec!(1.005), 1.01), (dec!(-1.005), -1.01)] {
            let line = InvoiceLineItem {
                unit_price_currency: Some(amount),
                original_net_amount_currency: Some(amount),
                original_vat_amount_currency: Some(amount),
                net_amount_currency: Some(amount),
                vat_amount_currency: Some(amount),
                gross_amount_currency: Some(amount),
                excise_amount_currency: Some(amount),
                discount_net_value_currency: Some(amount),
                discount_gross_value_currency: Some(amount),
                discount_vat_value_currency: Some(amount),
                ..discounted()
            };
            let body = sent(&ron_priced_in_eur(vec![line])).await;
            for object in [&body, &body["invoiceDetails"][0]] {
                assert_numbers(
                    object,
                    &[
                        ("originalNetAmountCurrency", rounded),
                        ("originalVatAmountCurrency", rounded),
                        ("netAmountCurrency", rounded),
                        ("vatAmountCurrency", rounded),
                        ("grossAmountCurrency", rounded),
                        ("exciseAmountCurrency", rounded),
                        ("discountNetValueCurrency", rounded),
                        ("discountGrossValueCurrency", rounded),
                        ("discountVatValueCurrency", rounded),
                    ],
                );
            }
            let unit_price = &body["invoiceDetails"][0]["unitPriceCurrency"];
            assert_eq!(unit_price.as_f64().unwrap(), rounded.signum() * 1.005);
        }
    }

    #[tokio::test]
    async fn every_line_needs_every_required_amount() {
        let cases: [(&str, Change); 6] = [
            ("unit_price", |line| line.unit_price_currency = None),
            ("original_net_amount", |line| {
                line.original_net_amount_currency = None
            }),
            ("original_vat_amount", |line| {
                line.original_vat_amount_currency = None
            }),
            ("net_amount", |line| line.net_amount_currency = None),
            ("vat_amount", |line| line.vat_amount_currency = None),
            ("gross_amount", |line| line.gross_amount_currency = None),
        ];
        for (field, clear) in cases {
            let mut incomplete = priced_in_eur();
            clear(&mut incomplete);
            let request = ron_priced_in_eur(vec![priced_in_eur(), incomplete]);
            let problem = missing_explained(&format!("items[1].{field}_currency"));
            assert_problems(&request, &[&problem]).await;
        }
    }

    #[tokio::test]
    async fn only_the_first_missing_amount_is_explained() {
        let without_gross = InvoiceLineItem {
            gross_amount_currency: None,
            ..priced_in_eur()
        };
        assert_problems(
            &ron_priced_in_eur(vec![line(), without_gross]),
            &[
                &missing_explained("items[0].unit_price_currency"),
                &missing("items[0].original_net_amount_currency"),
                &missing("items[0].original_vat_amount_currency"),
                &missing("items[0].net_amount_currency"),
                &missing("items[0].vat_amount_currency"),
                &missing("items[0].gross_amount_currency"),
                &missing("items[1].gross_amount_currency"),
            ],
        )
        .await;
    }

    /// The amounts are only needed with a usable rate, so their problems are left out.
    #[tokio::test]
    async fn an_unusable_rate_is_reported_alone() {
        for (exchange_rate, problem) in [
            (None, missing_explained("exchange_rate")),
            (
                Some(dec!(0)),
                "exchange_rate must be greater than 0".to_owned(),
            ),
            (
                Some(dec!(-1)),
                "exchange_rate must be greater than 0".to_owned(),
            ),
        ] {
            let ron = InvoiceRequestV2 {
                exchange_rate,
                ..ron_priced_in_eur(vec![line()])
            };
            let eur = InvoiceRequestV2 {
                reference_currency_code: Some("RON".into()),
                exchange_rate,
                ..in_eur(vec![line()])
            };
            for request in [ron, eur] {
                assert_problems(&request, &[&problem]).await;
            }
        }
    }

    #[tokio::test]
    async fn currency_problems_come_with_the_other_problems_of_the_invoice() {
        let request = InvoiceRequestV2 {
            series: "A B".into(),
            exchange_rate: None,
            ..ron_priced_in_eur(vec![InvoiceLineItem {
                item_external_id: String::new(),
                ..priced_in_eur()
            }])
        };
        assert_problems(
            &request,
            &[
                "series cannot contain spaces",
                "items[0].item_external_id is required",
                &missing_explained("exchange_rate"),
            ],
        )
        .await;

        let request = InvoiceRequestV2 {
            exchange_rate: None,
            ..ron_priced_in_eur(vec![])
        };
        assert_problems(&request, &["items must contain at least one line"]).await;
    }
}

/// One set of amounts, in a foreign currency, which Keez bills in that currency.
mod one_foreign_currency {
    use super::*;

    #[tokio::test]
    async fn is_sent_with_its_plain_amounts_only() {
        let body = sent(&in_eur(vec![line()])).await;
        assert_eq!(body["currencyCode"], "EUR");
        assert_numbers(
            &body,
            &[
                ("netAmount", 100.0),
                ("vatAmount", 21.0),
                ("grossAmount", 121.0),
            ],
        );
        assert!(body.get("exchangeRate").is_none());
        assert!(body.get("referenceCurrencyCode").is_none());
        assert_eq!(currency_keys(&body), [""; 0]);
    }

    #[tokio::test]
    async fn accepts_a_rate_of_1() {
        let request = InvoiceRequestV2 {
            exchange_rate: Some(dec!(1.00)),
            ..in_eur(vec![line()])
        };
        let body = sent(&request).await;
        assert_eq!(body["exchangeRate"], 1);
        assert_eq!(currency_keys(&body), [""; 0]);
    }

    #[tokio::test]
    async fn accepts_its_own_currency_as_the_reference() {
        for (currency_code, exchange_rate) in [("EUR", None), ("EUR", Some(dec!(1))), ("eur", None)]
        {
            let request = InvoiceRequestV2 {
                currency_code: currency_code.into(),
                reference_currency_code: Some("EUR".into()),
                exchange_rate,
                ..in_eur(vec![line()])
            };
            let body = sent(&request).await;
            assert_eq!(body["currencyCode"], currency_code);
            assert_eq!(body["referenceCurrencyCode"], "EUR");
            assert_eq!(body["grossAmount"], 121);
            assert_eq!(currency_keys(&body), [""; 0]);
        }
    }

    /// Keez would drop them, or bill an amount in the wrong currency.
    #[tokio::test]
    async fn rejects_a_rate_or_a_second_set_of_amounts() {
        let eur = in_eur(vec![line()]);
        let with_rate = |rate| InvoiceRequestV2 {
            exchange_rate: Some(rate),
            ..eur.clone()
        };
        let unit_price = InvoiceLineItem {
            unit_price_currency: Some(dec!(482)),
            ..line()
        };
        for request in [
            with_rate(dec!(4.82)),
            // What a failed rate lookup returns.
            with_rate(dec!(0)),
            with_rate(dec!(-1)),
            in_eur(vec![unit_price]),
            in_eur(vec![line(), with_ron_amounts()]),
            InvoiceRequestV2 {
                exchange_rate: Some(dec!(1)),
                ..in_eur(vec![with_ron_amounts()])
            },
            InvoiceRequestV2 {
                exchange_rate: Some(dec!(4.82)),
                ..in_eur(vec![with_ron_amounts()])
            },
        ] {
            for reference in [None, Some(""), Some("  ")] {
                let request = InvoiceRequestV2 {
                    reference_currency_code: reference.map(Into::into),
                    ..request.clone()
                };
                assert_problems(&request, &[NO_REFERENCE]).await;
            }
            for reference in ["eur", " EUR "] {
                let request = InvoiceRequestV2 {
                    reference_currency_code: Some(reference.into()),
                    ..request.clone()
                };
                assert_problems(&request, &[SAME_REFERENCE]).await;
            }
        }
    }

    #[tokio::test]
    async fn rejects_any_single_currency_amount() {
        let on_header: [fn(&mut InvoiceRequestV2, Option<Decimal>); 9] = [
            |invoice, amount| invoice.original_net_amount_currency = amount,
            |invoice, amount| invoice.original_vat_amount_currency = amount,
            |invoice, amount| invoice.net_amount_currency = amount,
            |invoice, amount| invoice.vat_amount_currency = amount,
            |invoice, amount| invoice.gross_amount_currency = amount,
            |invoice, amount| invoice.excise_amount_currency = amount,
            |invoice, amount| invoice.discount_net_value_currency = amount,
            |invoice, amount| invoice.discount_gross_value_currency = amount,
            |invoice, amount| invoice.discount_vat_value_currency = amount,
        ];
        let on_line: [fn(&mut InvoiceLineItem, Option<Decimal>); 10] = [
            |line, amount| line.unit_price_currency = amount,
            |line, amount| line.original_net_amount_currency = amount,
            |line, amount| line.original_vat_amount_currency = amount,
            |line, amount| line.net_amount_currency = amount,
            |line, amount| line.vat_amount_currency = amount,
            |line, amount| line.gross_amount_currency = amount,
            |line, amount| line.excise_amount_currency = amount,
            |line, amount| line.discount_net_value_currency = amount,
            |line, amount| line.discount_gross_value_currency = amount,
            |line, amount| line.discount_vat_value_currency = amount,
        ];
        let amount = Some(dec!(-0.01));
        for set in on_header {
            let mut request = in_eur(vec![line()]);
            set(&mut request, amount);
            assert_problems(&request, &[NO_REFERENCE]).await;
        }
        for set in on_line {
            let mut request = in_eur(vec![line()]);
            set(&mut request.items[0], amount);
            assert_problems(&request, &[NO_REFERENCE]).await;
        }

        // Amounts of 0 say nothing, and are not sent.
        let mut request = in_eur(vec![line()]);
        for set in on_header {
            set(&mut request, Some(dec!(0)));
        }
        for set in on_line {
            set(&mut request.items[0], Some(dec!(0.00)));
        }
        assert_eq!(currency_keys(&sent(&request).await), [""; 0]);
    }

    /// The invoice that Keez issued for 482 EUR instead of 100 EUR.
    #[tokio::test]
    async fn rejects_ron_amounts_next_to_eur_ones() {
        let request = InvoiceRequestV2 {
            exchange_rate: Some(dec!(4.82)),
            ..in_eur(vec![priced_in_eur()])
        };
        assert_problems(&request, &[NO_REFERENCE]).await;
    }
}

mod ron_only {
    use super::*;

    #[tokio::test]
    async fn sends_no_currency_amounts() {
        for reference in [None, Some(""), Some(" "), Some("RON"), Some("ron")] {
            for exchange_rate in [None, Some(dec!(1))] {
                let request = InvoiceRequestV2 {
                    reference_currency_code: reference.map(Into::into),
                    exchange_rate,
                    gross_amount_currency: Some(dec!(100)),
                    discount_net_value_currency: Some(dec!(10)),
                    ..invoice(vec![discounted_in_eur()])
                };
                let body = sent(&request).await;
                assert_eq!(currency_keys(&body), [""; 0]);
                assert_eq!(
                    body.get("referenceCurrencyCode").and_then(Value::as_str),
                    reference.filter(|code| !code.trim().is_empty())
                );
                assert_eq!(body.get("exchangeRate").is_some(), exchange_rate.is_some());
            }
        }
    }

    #[tokio::test]
    async fn passes_a_rate_through() {
        let request = InvoiceRequestV2 {
            exchange_rate: Some(dec!(4.9767)),
            ..invoice(vec![line()])
        };
        assert_eq!(sent(&request).await["exchangeRate"], 4.9767);
    }

    /// A blank reference names no currency.
    #[tokio::test]
    async fn rejects_a_foreign_price_with_a_blank_reference() {
        let request = InvoiceRequestV2 {
            reference_currency_code: Some(" ".into()),
            ..ron_priced_in_eur(vec![priced_in_eur()])
        };
        assert_problems(&request, &[UNNAMED_CURRENCY]).await;
    }

    /// The foreign price would be lost without the name of its currency.
    #[tokio::test]
    async fn rejects_a_rate_next_to_currency_amounts() {
        let set: [fn(&mut InvoiceLineItem); 6] = [
            |line| line.unit_price_currency = Some(dec!(50)),
            |line| line.original_net_amount_currency = Some(dec!(50)),
            |line| line.original_vat_amount_currency = Some(dec!(50)),
            |line| line.net_amount_currency = Some(dec!(50)),
            |line| line.vat_amount_currency = Some(dec!(0)),
            |line| line.gross_amount_currency = Some(dec!(50)),
        ];
        for set in set {
            for rate in [dec!(4.9767), dec!(0)] {
                let mut request = InvoiceRequestV2 {
                    exchange_rate: Some(rate),
                    ..invoice(vec![line(), line()])
                };
                set(&mut request.items[1]);
                assert_problems(&request, &[UNNAMED_CURRENCY]).await;
            }
        }
    }
}
