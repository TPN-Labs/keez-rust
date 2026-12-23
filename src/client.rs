use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::HeaderMap;
use reqwest::{Method, RequestBuilder, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tracing::{error, warn};

use crate::auth::LastRefresh;
use crate::error::{ApiError, Error, with_causes};
use crate::http::{Answer, REQUEST_TIMEOUT, RetryPolicy, SendError};
use crate::validate::{Problems, path_id};
use crate::{InvoiceClient, ItemClient, NomenclatureClient};

/// Keez environment to talk to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    /// Production, `https://app.keez.ro`.
    Live,
    /// Staging, `https://staging.keez.ro`.
    Staging,
}

impl Environment {
    /// Base URL of the environment.
    pub fn base_url(self) -> &'static str {
        match self {
            Self::Live => "https://app.keez.ro",
            Self::Staging => "https://staging.keez.ro",
        }
    }
}

/// Configures a [`KeezClient`]. Created by [`KeezClient::builder`].
#[must_use]
pub struct KeezClientBuilder {
    application_id: String,
    client_eid: String,
    secret: String,
    base_url: String,
    retry: RetryPolicy,
    timeout: Option<Duration>,
}

impl KeezClientBuilder {
    /// Maximum retries for transient failures. Defaults to 3; 0 disables retries.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.retry.max_retries = max_retries;
        self
    }

    /// Longest random delay before the first retry, doubled for each further one.
    /// Defaults to 1 second.
    ///
    /// The delay is added to the time that Keez asks for in `Retry-After`.
    pub fn retry_base_delay(mut self, delay: Duration) -> Self {
        self.retry.base_delay = delay;
        self
    }

    /// Longest delay before any retry, even if Keez asks for more in `Retry-After`.
    /// Defaults to 30 seconds.
    pub fn retry_max_delay(mut self, delay: Duration) -> Self {
        self.retry.max_delay = delay;
        self
    }

    /// Time limit for each attempt of a request. Defaults to 30 seconds; `None` is no limit.
    ///
    /// PDF downloads are always given at least 60 seconds. To limit a whole call,
    /// retries included, wrap it in `tokio::time::timeout`.
    /// [`build`](Self::build) rejects a limit of zero, which no request could meet.
    pub fn timeout(mut self, timeout: Option<Duration>) -> Self {
        self.timeout = timeout;
        self
    }

    /// Also retry POST and PATCH on HTTP 502, 503 and 504 and network errors.
    ///
    /// Off by default: Keez may have applied the request even though the client
    /// saw a failure, so a retry can, for example, create a second invoice.
    pub fn retry_non_idempotent_requests(mut self, enabled: bool) -> Self {
        self.retry.retry_non_idempotent = enabled;
        self
    }

    /// Overrides the environment's base URL, e.g. to target a mock server in tests.
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Builds the client. No request is sent until the first API call.
    pub fn build(self) -> Result<KeezClient, Error> {
        let base_url = self.check()?;
        let mut http = reqwest::Client::builder();
        if let Some(timeout) = self.timeout {
            http = http.timeout(timeout);
        }
        let http = http
            .build()
            .map_err(|e| Error::validation(format!("Failed to create the HTTP client: {e}")))?;
        Ok(KeezClient {
            inner: Arc::new(Inner {
                application_id: self.application_id,
                client_eid: self.client_eid,
                secret: self.secret,
                base_url,
                retry: self.retry,
                timeout: self.timeout,
                http,
                token: Mutex::new(None),
            }),
        })
    }

    /// Reports every unusable option at once. The secret's value is never shown.
    fn check(&self) -> Result<Url, Error> {
        let mut problems = Problems::default();
        if self.application_id.trim().is_empty() {
            problems.push("application_id must be a non-empty string");
        }
        if self.client_eid.trim().is_empty() {
            problems.push("client_eid must be a non-empty string");
        } else if let Err(error) = path_id(&self.client_eid, "client EID") {
            problems.push(error.to_string());
        }
        if self.secret.trim().is_empty() {
            problems.push("secret must be a non-empty string");
        }
        if self.timeout.is_some_and(|timeout| timeout.is_zero()) {
            problems.push("timeout must be longer than zero, or None for no limit");
        }
        let base_url = Url::parse(&self.base_url)
            .map_err(|e| e.to_string())
            .and_then(|url| match url.cannot_be_a_base() {
                true => Err("cannot be a base".to_owned()),
                false => Ok(url),
            });
        if let Err(problem) = &base_url {
            problems.push(format!("Invalid base URL {:?}: {problem}", self.base_url));
        }
        problems.into_result("KeezClient options")?;
        Ok(base_url.expect("a bad base URL is one of the problems"))
    }
}

impl fmt::Debug for KeezClientBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeezClientBuilder")
            .field("application_id", &self.application_id)
            .field("client_eid", &self.client_eid)
            .field("base_url", &self.base_url)
            .field("retry", &self.retry)
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

pub(crate) struct Inner {
    pub application_id: String,
    pub client_eid: String,
    pub secret: String,
    pub base_url: Url,
    pub retry: RetryPolicy,
    /// Also the default of `http`.
    pub timeout: Option<Duration>,
    pub http: reqwest::Client,
    pub token: Mutex<Option<LastRefresh>>,
}

/// Client for the Keez API.
///
/// Access tokens are obtained and refreshed automatically. Clones are cheap and
/// share the same connection pool and token.
#[derive(Clone)]
pub struct KeezClient {
    pub(crate) inner: Arc<Inner>,
}

impl fmt::Debug for KeezClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeezClient")
            .field("application_id", &self.inner.application_id)
            .field("client_eid", &self.inner.client_eid)
            .field("base_url", &self.inner.base_url.as_str())
            .finish_non_exhaustive()
    }
}

impl KeezClient {
    /// Creates a client with default settings.
    pub fn new(
        application_id: impl Into<String>,
        client_eid: impl Into<String>,
        secret: impl Into<String>,
        environment: Environment,
    ) -> Result<Self, Error> {
        Self::builder(application_id, client_eid, secret, environment).build()
    }

    /// Starts configuring a client.
    pub fn builder(
        application_id: impl Into<String>,
        client_eid: impl Into<String>,
        secret: impl Into<String>,
        environment: Environment,
    ) -> KeezClientBuilder {
        KeezClientBuilder {
            application_id: application_id.into(),
            client_eid: client_eid.into(),
            secret: secret.into(),
            base_url: environment.base_url().to_owned(),
            retry: RetryPolicy {
                max_retries: 3,
                base_delay: Duration::from_secs(1),
                max_delay: Duration::from_secs(30),
                retry_non_idempotent: false,
            },
            timeout: Some(REQUEST_TIMEOUT),
        }
    }

    /// Invoice operations.
    pub fn invoices(&self) -> InvoiceClient<'_> {
        InvoiceClient { client: self }
    }

    /// Item operations.
    pub fn items(&self) -> ItemClient<'_> {
        ItemClient { client: self }
    }

    /// Lists of measure units and payment types.
    pub fn nomenclature(&self) -> NomenclatureClient<'_> {
        NomenclatureClient { client: self }
    }

    pub(crate) fn url(&self, segments: &[&str]) -> Url {
        let mut url = self.inner.base_url.clone();
        url.path_segments_mut()
            .expect("base URL is checked when the client is built")
            .pop_if_empty()
            .extend(segments);
        url
    }

    /// Starts a request under `/api/v1.0/public-api`.
    pub(crate) fn request(
        &self,
        operation: Operation,
        method: Method,
        path: &[&str],
    ) -> Request<'_> {
        let mut segments = vec!["api", "v1.0", "public-api"];
        segments.extend(path);
        Request {
            client: self,
            operation,
            url: self.url(&segments),
            method,
            timeout: self.inner.timeout,
        }
    }

    /// Starts a request under `/api/v1.0/public-api/{clientEid}`.
    pub(crate) fn scoped_request(
        &self,
        operation: Operation,
        method: Method,
        path: &[&str],
    ) -> Request<'_> {
        let mut segments = vec![self.inner.client_eid.as_str()];
        segments.extend(path);
        self.request(operation, method, &segments)
    }
}

/// What a request does, as shown in errors.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Operation {
    /// Method of the crate, e.g. `invoices.create`.
    pub name: &'static str,
    /// Start of the error message, e.g. `Failed to create invoice`.
    pub failure: &'static str,
}

/// A request that has not been sent yet.
pub(crate) struct Request<'a> {
    client: &'a KeezClient,
    operation: Operation,
    method: Method,
    url: Url,
    timeout: Option<Duration>,
}

impl Request<'_> {
    /// Gives the request at least this long, for answers that can take a while.
    pub fn min_timeout(mut self, min: Duration) -> Self {
        self.timeout = self.timeout.map(|timeout| timeout.max(min));
        self
    }

    /// Sends the request without a body.
    pub async fn send(self) -> Result<Reply, Error> {
        self.execute(|request| request).await
    }

    /// Sends the request with query parameters.
    pub async fn send_query(self, query: &[(&str, String)]) -> Result<Reply, Error> {
        self.execute(|request| request.query(query)).await
    }

    /// Sends the request with a JSON body.
    pub async fn send_json(self, body: &impl Serialize) -> Result<Reply, Error> {
        self.execute(|request| request.json(body)).await
    }

    /// Sends the request, including retries.
    ///
    /// Keez can reject a token before it expires, so on the first 401 the request is
    /// repeated with a new one. This is safe for every method, because an
    /// unauthorized request was never processed.
    async fn execute(
        self,
        prepare: impl Fn(RequestBuilder) -> RequestBuilder,
    ) -> Result<Reply, Error> {
        let operation = self.operation;
        let token = self.client.token(None).await?;
        let mut result = self.send_with(&token, &prepare).await;
        let status = match &result {
            Ok((status, ..)) => Some(*status),
            Err(error) => error.status,
        };
        if status == Some(StatusCode::UNAUTHORIZED) {
            warn!(
                operation = operation.name,
                "Keez rejected the token, repeating the request once with a new one"
            );
            let token = self.client.token(Some(&token)).await?;
            result = self.send_with(&token, &prepare).await;
        }
        let error = match result {
            Ok((status, headers, body)) if status.is_success() => {
                return Ok(Reply {
                    status,
                    headers,
                    body,
                    operation,
                });
            }
            Ok((status, _, body)) => Error::Api(Box::new(ApiError::from_answer(
                operation.name,
                operation.failure,
                status,
                &body,
            ))),
            Err(SendError {
                sent: false,
                source,
                ..
            }) => {
                let message = format!("{}: {}", operation.failure, with_causes(&source));
                Error::Api(Box::new(ApiError::not_sent(operation.name, message)))
            }
            Err(SendError { status, source, .. }) => Error::Network {
                operation: operation.name,
                message: format!("{}: {source}", operation.failure),
                status,
                source,
            },
        };
        error!("{error}");
        Err(error)
    }

    async fn send_with(
        &self,
        token: &str,
        prepare: impl Fn(RequestBuilder) -> RequestBuilder,
    ) -> Result<Answer, SendError> {
        let inner = &self.client.inner;
        inner
            .retry
            .send(&self.method, false, || {
                let request = inner
                    .http
                    .request(self.method.clone(), self.url.clone())
                    .bearer_auth(token);
                prepare(match self.timeout {
                    Some(timeout) => request.timeout(timeout),
                    None => request,
                })
            })
            .await
    }
}

/// A successful response.
pub(crate) struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
    operation: Operation,
}

impl Reply {
    /// The external ID of what the request created. `missing` is the error message if Keez
    /// did not return one.
    pub fn created_id(&self, missing: &str) -> Result<String, Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Created {
            external_id: Option<String>,
        }

        let created: Option<Created> = if self.body.trim_ascii().is_empty() {
            None
        } else {
            self.json()?
        };
        match created.and_then(|created| created.external_id) {
            Some(id) if !id.is_empty() => Ok(id),
            _ => {
                let error = Error::Api(Box::new(ApiError::with_answer(
                    self.operation.name,
                    missing.to_owned(),
                    self.status,
                    &self.body,
                )));
                error!("{error}");
                Err(error)
            }
        }
    }

    pub fn json<T: DeserializeOwned>(&self) -> Result<T, Error> {
        serde_json::from_slice(&self.body).map_err(|source| {
            let error = Error::Decode {
                operation: self.operation.name,
                message: format!(
                    "{}: Keez returned an unexpected response (HTTP {}): {source}",
                    self.operation.failure,
                    self.status.as_u16()
                ),
                status: self.status,
                source,
            };
            error!("{error}");
            error
        })
    }

    /// The error for a body that is not what was asked for. `problem` completes
    /// "Keez returned ...".
    pub fn unusable(&self, problem: &str) -> Error {
        let error = Error::Api(Box::new(ApiError::unusable_body(
            self.operation.name,
            format!("{}: Keez returned {problem}", self.operation.failure),
            self.status,
            &self.body,
        )));
        error!("{error}");
        error
    }
}

/// Response of the operations that create a resource.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Created {
    pub external_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The timeouts of an ordinary request and of one that needs at least a minute.
    fn timeouts(
        configure: impl Fn(KeezClientBuilder) -> KeezClientBuilder,
    ) -> [Option<Duration>; 2] {
        let builder = KeezClient::builder("app-id", "client-eid", "s3cret", Environment::Staging);
        let client = configure(builder).build().unwrap();
        let request = || {
            let operation = Operation {
                name: "items.get_all",
                failure: "Failed to get all items",
            };
            client.scoped_request(operation, Method::GET, &["items"])
        };
        [
            request().timeout,
            request().min_timeout(Duration::from_secs(60)).timeout,
        ]
    }

    #[test]
    fn a_minimum_timeout_only_ever_allows_more_time() {
        let seconds = |s| Some(Duration::from_secs(s));
        assert_eq!(timeouts(|b| b), [seconds(30), seconds(60)]);
        for (timeout, expected) in [
            (seconds(5), [seconds(5), seconds(60)]),
            (seconds(90), [seconds(90), seconds(90)]),
            (None, [None, None]),
        ] {
            assert_eq!(timeouts(|b| b.timeout(timeout)), expected);
        }
    }
}
