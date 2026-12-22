use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::{Method, RequestBuilder, Url};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tracing::{debug, error};

use crate::error::Error;
use crate::http::{REQUEST_TIMEOUT, RetryPolicy, error_message};
use crate::{InvoiceClient, ItemClient};

/// Tokens are refreshed this long before they actually expire.
const TOKEN_EXPIRY_BUFFER: Duration = Duration::from_secs(5 * 60);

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
}

impl KeezClientBuilder {
    /// Maximum retries for transient failures. Defaults to 3; 0 disables retries.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.retry.max_retries = max_retries;
        self
    }

    /// Delay before the first retry, doubled for each further one. Defaults to 1 second.
    pub fn retry_delay(mut self, delay: Duration) -> Self {
        self.retry.initial_delay = delay;
        self
    }

    /// Also retry POST and PATCH on 5xx responses and network errors.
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
        let base_url = Url::parse(&self.base_url)
            .map_err(|e| Error::Config(format!("base URL {:?}: {e}", self.base_url)))?;
        if base_url.cannot_be_a_base() {
            return Err(Error::Config(format!(
                "base URL {:?} cannot be a base",
                self.base_url
            )));
        }
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|e| Error::Config(e.to_string()))?;
        Ok(KeezClient {
            inner: Arc::new(Inner {
                application_id: self.application_id,
                client_eid: self.client_eid,
                secret: self.secret,
                base_url,
                retry: self.retry,
                http,
                token: Mutex::new(None),
            }),
        })
    }
}

impl fmt::Debug for KeezClientBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeezClientBuilder")
            .field("application_id", &self.application_id)
            .field("client_eid", &self.client_eid)
            .field("base_url", &self.base_url)
            .field("retry", &self.retry)
            .finish_non_exhaustive()
    }
}

struct Inner {
    application_id: String,
    client_eid: String,
    secret: String,
    base_url: Url,
    retry: RetryPolicy,
    http: reqwest::Client,
    token: Mutex<Option<Token>>,
}

struct Token {
    value: String,
    refresh_at: Instant,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
}

/// Client for the Keez API.
///
/// Access tokens are obtained and refreshed automatically. Clones are cheap and
/// share the same connection pool and token.
#[derive(Clone)]
pub struct KeezClient {
    inner: Arc<Inner>,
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
                initial_delay: Duration::from_secs(1),
                retry_non_idempotent: false,
            },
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

    fn url(&self, segments: &[&str]) -> Url {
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
        operation: &'static str,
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
            timeout: REQUEST_TIMEOUT,
        }
    }

    /// Starts a request under `/api/v1.0/public-api/{clientEid}`.
    pub(crate) fn scoped_request(
        &self,
        operation: &'static str,
        method: Method,
        path: &[&str],
    ) -> Request<'_> {
        let mut segments = vec![self.inner.client_eid.as_str()];
        segments.extend(path);
        self.request(operation, method, &segments)
    }

    async fn token(&self) -> Result<String, Error> {
        // Held across the refresh so that concurrent callers share a single one.
        let mut token = self.inner.token.lock().await;
        if let Some(token) = token.as_ref().filter(|t| Instant::now() < t.refresh_at) {
            return Ok(token.value.clone());
        }
        debug!("Keez token missing or expiring, refreshing");
        let fresh = self.fetch_token().await.inspect_err(|e| error!("{e}"))?;
        Ok(token.insert(fresh).value.clone())
    }

    async fn fetch_token(&self) -> Result<Token, Error> {
        let transport_error = |e: reqwest::Error| Error::Auth {
            message: e.to_string(),
            status: None,
            source: Some(e),
        };
        let requested_at = Instant::now();
        let response = self
            .inner
            .http
            .post(self.url(&["idp", "connect", "token"]))
            .form(&[
                (
                    "client_id",
                    format!("app{}", self.inner.application_id).as_str(),
                ),
                ("client_secret", &self.inner.secret),
                ("grant_type", "client_credentials"),
                ("scope", "public-api"),
            ])
            .send()
            .await
            .map_err(transport_error)?;
        let status = response.status();
        let body = response.bytes().await.map_err(transport_error)?;
        if !status.is_success() {
            return Err(Error::Auth {
                message: error_message(status, &body),
                status: Some(status),
                source: None,
            });
        }
        let token: TokenResponse =
            serde_json::from_slice(&body).map_err(|source| Error::Decode {
                operation: "authenticate",
                source,
            })?;
        let lifetime = Duration::from_secs(token.expires_in).saturating_sub(TOKEN_EXPIRY_BUFFER);
        Ok(Token {
            value: token.access_token,
            refresh_at: requested_at + lifetime,
        })
    }
}

/// A request that has not been sent yet.
pub(crate) struct Request<'a> {
    client: &'a KeezClient,
    operation: &'static str,
    method: Method,
    url: Url,
    timeout: Duration,
}

impl Request<'_> {
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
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

    async fn execute(
        self,
        prepare: impl Fn(RequestBuilder) -> RequestBuilder,
    ) -> Result<Reply, Error> {
        let token = self.client.token().await?;
        let inner = &self.client.inner;
        let operation = self.operation;
        let result = inner
            .retry
            .send(&self.method, || {
                prepare(
                    inner
                        .http
                        .request(self.method.clone(), self.url.clone())
                        .bearer_auth(&token)
                        .timeout(self.timeout),
                )
            })
            .await;
        let error = match result {
            Ok((status, body)) if status.is_success() => return Ok(Reply { operation, body }),
            Ok((status, body)) => Error::Api {
                operation,
                message: error_message(status, &body),
                status: Some(status),
                source: None,
            },
            Err(e) => Error::Api {
                operation,
                message: e.to_string(),
                status: None,
                source: Some(e),
            },
        };
        error!("{error}");
        Err(error)
    }
}

/// Body of a successful response.
pub(crate) struct Reply {
    operation: &'static str,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, Error> {
        serde_json::from_slice(&self.body).map_err(|source| Error::Decode {
            operation: self.operation,
            source,
        })
    }
}

/// Response of the operations that create a resource.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Created {
    pub external_id: String,
}
