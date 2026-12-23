use std::time::{Duration, Instant};

use reqwest::{Method, StatusCode};
use serde_json::Value;
use tracing::{debug, error};

use crate::KeezClient;
use crate::error::{Error, answer_reason, with_causes};
use crate::http::SendError;

/// Tokens are refreshed this long before they expire, or a tenth of their lifetime
/// if that is shorter, so that a short-lived token is not outdated when it arrives.
const TOKEN_EXPIRY_BUFFER: Duration = Duration::from_secs(5 * 60);

/// Outcome of the last token request.
pub(crate) type LastRefresh = Result<Token, RefreshFailure>;

pub(crate) struct Token {
    value: String,
    received_at: Instant,
    refresh_at: Instant,
}

/// Kept for the calls that were waiting for the token request when it failed.
pub(crate) struct RefreshFailure {
    at: Instant,
    message: String,
    status: Option<StatusCode>,
}

/// The fields of an [`Error::Auth`].
struct FetchError {
    message: String,
    status: Option<StatusCode>,
    source: Option<reqwest::Error>,
}

impl From<SendError> for FetchError {
    fn from(error: SendError) -> Self {
        Self {
            message: error.source.to_string(),
            status: error.status,
            source: Some(error.source),
        }
    }
}

struct TokenResponse {
    access_token: String,
    /// In seconds.
    expires_in: f64,
}

impl KeezClient {
    /// Returns a valid access token, requesting one if needed.
    ///
    /// `rejected` is a token that Keez no longer accepts. It is only returned
    /// again if Keez itself hands it out again, while a token that has replaced
    /// it in the meantime is returned as is.
    pub(crate) async fn token(&self, rejected: Option<&str>) -> Result<String, Error> {
        let asked_at = Instant::now();
        // Held across the refresh so that concurrent callers share a single one.
        let mut last = self.inner.token.lock().await;
        match last.as_ref() {
            Some(Ok(token))
                if Instant::now() < token.refresh_at && rejected != Some(&token.value) =>
            {
                return Ok(token.value.clone());
            }
            // This call was waiting for that refresh, so it shares the outcome, even a
            // token that is already outdated or was rejected before. Otherwise the
            // waiting calls would go through all retries one by one.
            Some(Ok(token)) if token.received_at > asked_at => {
                return Ok(token.value.clone());
            }
            Some(Err(failure)) if failure.at > asked_at => {
                return Err(Error::Auth {
                    message: failure.message.clone(),
                    status: failure.status,
                    source: None,
                });
            }
            _ => {}
        }
        debug!("Keez token missing, rejected or expiring, refreshing");
        // Forgotten first, in case the caller drops this future during the refresh.
        *last = None;
        match self.fetch_token().await {
            Ok(token) => {
                let value = token.value.clone();
                *last = Some(Ok(token));
                Ok(value)
            }
            Err(FetchError {
                message,
                status,
                source,
            }) => {
                *last = Some(Err(RefreshFailure {
                    at: Instant::now(),
                    // The waiting calls get no `source` that would name the cause.
                    message: source
                        .as_ref()
                        .map_or_else(|| message.clone(), |source| with_causes(source)),
                    status,
                }));
                let error = Error::Auth {
                    message,
                    status,
                    source,
                };
                error!("{error}");
                Err(error)
            }
        }
    }

    async fn fetch_token(&self) -> Result<Token, FetchError> {
        let inner = &self.inner;
        let url = self.url(&["idp", "connect", "token"]);
        let client_id = format!("app{}", inner.application_id);
        let form = [
            ("client_id", client_id.as_str()),
            ("client_secret", &inner.secret),
            ("grant_type", "client_credentials"),
            ("scope", "public-api"),
        ];
        // The lifetime starts when Keez issues the token, so a slow response or a
        // retry must not extend it.
        let requested_at = Instant::now();
        // Asking for a token twice has no side effects, unlike the other POST requests.
        let (status, _, body) = inner
            .retry
            .send(&Method::POST, true, || {
                inner.http.post(url.clone()).form(&form)
            })
            .await?;
        let failure = |message| FetchError {
            message,
            status: Some(status),
            source: None,
        };
        if !status.is_success() {
            return Err(failure(answer_reason(status, &body)));
        }
        let token = parse_token(&body).map_err(|problem| {
            failure(format!(
                "Unexpected token response: {problem} (HTTP {})",
                status.as_u16()
            ))
        })?;
        Ok(Token {
            value: token.access_token,
            received_at: Instant::now(),
            refresh_at: refresh_at(requested_at, token.expires_in),
        })
    }
}

/// When to replace a token that lives for `expires_in` seconds.
///
/// A lifetime too long to be represented counts as over, like in `keez-node`.
fn refresh_at(requested_at: Instant, expires_in: f64) -> Instant {
    let lifetime = Duration::try_from_secs_f64(expires_in).unwrap_or_default();
    let buffer = TOKEN_EXPIRY_BUFFER.min(lifetime / 10);
    requested_at
        .checked_add(lifetime - buffer)
        .unwrap_or(requested_at)
}

/// Names the bad field without its value, and without the JSON error, because
/// either could reveal a usable token.
fn parse_token(body: &[u8]) -> Result<TokenResponse, &'static str> {
    let json: Value = serde_json::from_slice(body).unwrap_or_default();
    let access_token = json["access_token"]
        .as_str()
        .filter(|token| !token.is_empty())
        .ok_or("access_token is missing or not a string")?;
    let expires_in = json["expires_in"]
        .as_f64()
        .filter(|seconds| *seconds > 0.0)
        .ok_or("expires_in is missing or not a positive number")?;
    // Every request sends the token as Bearer. The type is case-insensitive
    // (RFC 6749, section 5.1).
    let is_bearer = match &json["token_type"] {
        Value::Null => true,
        Value::String(token_type) => token_type.eq_ignore_ascii_case("bearer"),
        _ => false,
    };
    if !is_bearer {
        return Err("token_type is not Bearer");
    }
    Ok(TokenResponse {
        access_token: access_token.to_owned(),
        expires_in,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_refreshed_five_minutes_or_a_tenth_of_their_lifetime_early() {
        let start = Instant::now();
        for (expires_in, refresh_after) in [
            (3600.0, 3300.0),
            (3000.0, 2700.0),
            (300.0, 270.0),
            (10.0, 9.0),
            (0.5, 0.45),
            // Longer than a `Duration`, and than an `Instant` can be moved
            (1e306, 0.0),
            (1e19, 0.0),
        ] {
            assert_eq!(
                refresh_at(start, expires_in) - start,
                Duration::from_secs_f64(refresh_after),
                "{expires_in}"
            );
        }
    }
}
