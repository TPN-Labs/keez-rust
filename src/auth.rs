use std::time::{Duration, Instant};

use serde_json::Value;
use tracing::{debug, error};

use crate::KeezClient;
use crate::error::{Error, answer_reason};
use crate::http::{SendError, read};

/// Tokens are refreshed this long before they actually expire.
const TOKEN_EXPIRY_BUFFER: Duration = Duration::from_secs(5 * 60);

pub(crate) struct Token {
    value: String,
    refresh_at: Instant,
}

struct TokenResponse {
    access_token: String,
    expires_in: u64,
}

impl KeezClient {
    /// Returns a valid access token, requesting one if needed.
    pub(crate) async fn token(&self) -> Result<String, Error> {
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
        let transport_error = |e: SendError| Error::Auth {
            message: e.source.to_string(),
            status: e.status,
            source: Some(e.source),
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
            .map_err(|e| transport_error(e.into()))?;
        let (status, _, body) = read(response).await.map_err(transport_error)?;
        if !status.is_success() {
            return Err(Error::Auth {
                message: answer_reason(status, &body),
                status: Some(status),
                source: None,
            });
        }
        let token = parse_token(&body).map_err(|problem| Error::Auth {
            message: format!(
                "Unexpected token response: {problem} (HTTP {})",
                status.as_u16()
            ),
            status: Some(status),
            source: None,
        })?;
        let lifetime = Duration::from_secs(token.expires_in).saturating_sub(TOKEN_EXPIRY_BUFFER);
        Ok(Token {
            value: token.access_token,
            refresh_at: requested_at + lifetime,
        })
    }
}

/// Names the bad field without its value, and without the JSON error, because
/// either could reveal a usable token.
fn parse_token(body: &[u8]) -> Result<TokenResponse, &'static str> {
    let json: Value = serde_json::from_slice(body).unwrap_or_default();
    Ok(TokenResponse {
        access_token: json["access_token"]
            .as_str()
            .ok_or("access_token is missing or not a string")?
            .to_owned(),
        expires_in: json["expires_in"]
            .as_u64()
            .ok_or("expires_in is missing or not a whole number")?,
    })
}
