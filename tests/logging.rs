//! Keep this the only test here: `tracing` caches for the whole process whether
//! anyone listens to an event, so tests running in parallel could hide it.

mod common;

use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::{Arc, Mutex};

use common::*;
use keez_invoicing::{Environment, KeezClient};
use tracing::field::{Field, Visit};
use tracing::span;
use wiremock::ResponseTemplate;
use wiremock::matchers::method;

/// Collects the fields of the crate's warnings.
#[derive(Clone, Default)]
struct Warnings(Arc<Mutex<Vec<HashMap<&'static str, String>>>>);

impl tracing::Subscriber for Warnings {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() == tracing::Level::WARN && metadata.target().starts_with("keez_invoicing")
    }
    fn event(&self, event: &tracing::Event<'_>) {
        struct Fields(HashMap<&'static str, String>);
        impl Visit for Fields {
            fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
                self.0.insert(field.name(), format!("{value:?}"));
            }
            fn record_str(&mut self, field: &Field, value: &str) {
                self.0.insert(field.name(), value.to_owned());
            }
        }
        let mut fields = Fields(HashMap::new());
        event.record(&mut fields);
        self.0.lock().unwrap().push(fields.0);
    }
    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }
    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}

impl Warnings {
    /// The only warning since the last call.
    fn take_one(&self) -> HashMap<&'static str, String> {
        let mut warnings = std::mem::take(&mut *self.0.lock().unwrap());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        warnings.remove(0)
    }
}

#[tokio::test]
async fn logs_why_it_retries() {
    let warnings = Warnings::default();
    let _guard = tracing::subscriber::set_default(warnings.clone());

    let (server, _) = setup().await;
    wiremock::Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let client = builder(&server).max_retries(1).build().unwrap();
    client.items().get_all(None).await.unwrap_err();
    let warning = warnings.take_one();
    for (field, value) in [
        ("method", "GET"),
        ("status", "503"),
        ("attempt", "1"),
        ("max_retries", "1"),
        ("reason", "HTTP 503"),
    ] {
        assert_eq!(warning[field], value, "{field}");
    }
    assert!(warning.contains_key("delay"));

    let client = KeezClient::builder("app-id", "client-eid", "s3cret", Environment::Staging)
        .base_url(cut_off_server(""))
        .max_retries(1)
        .retry_base_delay(std::time::Duration::ZERO)
        .build()
        .unwrap();
    client.items().get_all(None).await.unwrap_err();
    let warning = warnings.take_one();
    assert!(!warning.contains_key("status"));
    assert!(
        warning["reason"].starts_with("error sending request"),
        "{warning:?}"
    );
}
