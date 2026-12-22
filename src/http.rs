use std::time::Duration;

use reqwest::header::HeaderMap;
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use tracing::warn;

pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub(crate) const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60);

/// Status, headers and body of a complete response.
pub(crate) type Answer = (StatusCode, HeaderMap, Vec<u8>);

/// Why there is no complete response.
pub(crate) struct SendError {
    /// Whether Keez may have received the request.
    pub sent: bool,
    /// Set if the connection was lost after the status had arrived.
    pub status: Option<StatusCode>,
    pub source: reqwest::Error,
}

impl From<reqwest::Error> for SendError {
    fn from(source: reqwest::Error) -> Self {
        Self {
            sent: true,
            status: None,
            source,
        }
    }
}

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
    ) -> Result<Answer, SendError> {
        let mut attempt = 0;
        loop {
            // Built separately because reqwest also reports a redirect to an
            // unsupported URL, which follows a sent request, as a builder error.
            let (client, request) = build().build_split();
            let request = request.map_err(|source| SendError {
                sent: false,
                status: None,
                source,
            })?;
            let result = match client.execute(request).await {
                Ok(response) => read(response).await,
                Err(error) => Err(error.into()),
            };
            let status = match &result {
                Ok((status, ..)) if status.is_success() => return result,
                Ok((status, ..)) => Some(*status),
                Err(error) if error.source.is_builder() => return result,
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

pub(crate) async fn read(mut response: Response) -> Result<Answer, SendError> {
    let status = response.status();
    let headers = std::mem::take(response.headers_mut());
    match response.bytes().await {
        Ok(body) => Ok((status, headers, body.into())),
        Err(source) => Err(SendError {
            sent: true,
            status: Some(status),
            source,
        }),
    }
}
