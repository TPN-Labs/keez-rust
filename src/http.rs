use std::time::Duration;

use reqwest::{Method, RequestBuilder, Response, StatusCode};
use tracing::warn;

pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub(crate) const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub(crate) struct RetryPolicy {
    pub max_retries: u32,
    pub initial_delay: Duration,
    pub retry_non_idempotent: bool,
}

impl RetryPolicy {
    /// `status` is `None` for a network error.
    ///
    /// A rate-limited request was never processed, so it is always safe to
    /// repeat. After a 5xx or a network error Keez may already have applied it
    /// (e.g. created the invoice), so POST and PATCH are not repeated by default.
    fn should_retry(&self, method: &Method, status: Option<StatusCode>, attempt: u32) -> bool {
        if attempt >= self.max_retries {
            return false;
        }
        match status.map(|s| s.as_u16()) {
            Some(429) => true,
            None | Some(500 | 502 | 503 | 504) => {
                self.retry_non_idempotent || method.is_idempotent()
            }
            Some(_) => false,
        }
    }

    fn delay(&self, attempt: u32) -> Duration {
        self.initial_delay
            .saturating_mul(2u32.saturating_pow(attempt))
    }

    /// Sends the request built by `build`, and reads the body, retrying transient failures.
    pub async fn send(
        &self,
        method: &Method,
        build: impl Fn() -> RequestBuilder,
    ) -> Result<(StatusCode, Vec<u8>), reqwest::Error> {
        let mut attempt = 0;
        loop {
            let result = match build().send().await {
                Ok(response) => read(response).await,
                Err(error) => Err(error),
            };
            let status = match &result {
                Ok((status, _)) if status.is_success() => return result,
                Ok((status, _)) => Some(*status),
                Err(error) if error.is_builder() => return result,
                Err(_) => None,
            };
            if !self.should_retry(method, status, attempt) {
                return result;
            }
            let delay = self.delay(attempt);
            attempt += 1;
            warn!(
                %method,
                status = status.map(|s| s.as_u16()),
                attempt,
                max_retries = self.max_retries,
                ?delay,
                "retrying Keez request"
            );
            tokio::time::sleep(delay).await;
        }
    }
}

async fn read(response: Response) -> Result<(StatusCode, Vec<u8>), reqwest::Error> {
    let status = response.status();
    Ok((status, response.bytes().await?.to_vec()))
}

/// Extracts Keez's `Message`, falling back to the raw body and then the status.
pub(crate) fn error_message(status: StatusCode, body: &[u8]) -> String {
    if let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) {
        if let Some(message) = json.get("Message").and_then(|m| m.as_str()) {
            return message.to_owned();
        }
    }
    match String::from_utf8_lossy(body).trim() {
        "" => status.to_string(),
        text => text.to_owned(),
    }
}
