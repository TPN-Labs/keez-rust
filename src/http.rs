use std::time::{Duration, SystemTime};

use reqwest::header::{HeaderMap, RETRY_AFTER};
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use tracing::warn;

use crate::error::with_causes;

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
    pub base_delay: Duration,
    pub max_delay: Duration,
    pub retry_non_idempotent: bool,
}

impl RetryPolicy {
    /// Whether a failed request is worth repeating, and safe to repeat.
    ///
    /// `status` is `None` if Keez did not answer, and `lost` is set if there is
    /// no complete answer.
    ///
    /// HTTP 500 is never retried: Keez reports validation errors with it, so the
    /// same request would only be rejected again. Neither is HTTP 401, even if the rest
    /// of the answer is lost: the same credentials would only be rejected again.
    ///
    /// A rate-limited request was never processed, so it is always safe to
    /// repeat. After another failure Keez may already have applied it (e.g.
    /// created the invoice), so POST and PATCH are not repeated by default.
    fn should_retry(
        &self,
        method: &Method,
        always: bool,
        status: Option<StatusCode>,
        lost: bool,
    ) -> bool {
        let status = status.map(|s| s.as_u16());
        let transient = match status {
            Some(429 | 502 | 503 | 504) => true,
            Some(401 | 500) => false,
            _ => lost,
        };
        let repeatable =
            always || self.retry_non_idempotent || method.is_idempotent() || status == Some(429);
        transient && repeatable
    }

    /// Sends the request built by `build`, and reads the body, retrying transient failures.
    ///
    /// `always` retries it like an idempotent request, whatever the method. Only
    /// for requests that are safe to repeat.
    pub async fn send(
        &self,
        method: &Method,
        always: bool,
        build: impl Fn() -> RequestBuilder,
    ) -> Result<Answer, SendError> {
        let mut retries = 0;
        loop {
            // Built separately because reqwest also reports a redirect to an
            // unsupported URL, which follows a sent request, as a builder error.
            let (client, request) = build().build_split();
            let request = request.map_err(|source| SendError {
                sent: false,
                status: None,
                source,
            })?;
            let mut asked_delay = Duration::ZERO;
            let result = match client.execute(request).await {
                Ok(response) => {
                    asked_delay =
                        retry_after(response.status(), response.headers(), SystemTime::now());
                    read(response).await
                }
                Err(error) => Err(error.into()),
            };
            let (status, lost) = match &result {
                Ok((status, ..)) if status.is_success() => return result,
                Ok((status, ..)) => (Some(*status), false),
                Err(error) if error.source.is_builder() => return result,
                Err(error) => (error.status, true),
            };
            if retries >= self.max_retries || !self.should_retry(method, always, status, lost) {
                return result;
            }
            retries += 1;
            let delay = retry_delay(
                retries,
                self.base_delay,
                self.max_delay,
                asked_delay,
                fastrand::f64(),
            );
            let reason = match &result {
                Ok((status, ..)) => format!("HTTP {}", status.as_u16()),
                Err(error) => with_causes(&error.source),
            };
            warn!(
                %method,
                status = status.map(|s| s.as_u16()),
                attempt = retries,
                max_retries = self.max_retries,
                ?delay,
                reason,
                "retrying Keez request"
            );
            tokio::time::sleep(delay).await;
        }
    }
}

/// How long to wait before retry number `attempt`, which is 1 for the first one.
///
/// A random time up to `base`, doubled on every retry, so that requests that
/// failed together are not retried together. It is added to `retry_after`, the
/// time Keez asks for, and `random`, from 0 to 1, picks it within what is left
/// below `max`. If Keez asks for more than `max`, it is subtracted from `max`.
fn retry_delay(
    attempt: u32,
    base: Duration,
    max: Duration,
    retry_after: Duration,
    random: f64,
) -> Duration {
    let doubled = 2u32.saturating_pow(attempt.saturating_sub(1));
    let longest = base.saturating_mul(doubled).min(max);
    if retry_after > max {
        max.saturating_sub(longest.min(max / 2).mul_f64(random))
    } else {
        retry_after.saturating_add(longest.min(max - retry_after).mul_f64(random))
    }
}

/// The time asked for in `Retry-After`: a number of seconds, or an HTTP date
/// (RFC 9110, section 10.2.3). Zero if it is missing, unusable or does not apply.
fn retry_after(status: StatusCode, headers: &HeaderMap, now: SystemTime) -> Duration {
    if !matches!(status.as_u16(), 429 | 503) {
        return Duration::ZERO;
    }
    let value = headers
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .trim();
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        // Only fails for a number that is too large
        return Duration::from_secs(value.parse().unwrap_or(u64::MAX));
    }
    httpdate::parse_http_date(value)
        .ok()
        .and_then(|date| date.duration_since(now).ok())
        .unwrap_or_default()
}

async fn read(mut response: Response) -> Result<Answer, SendError> {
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

#[cfg(test)]
mod tests {
    use reqwest::header::{HeaderValue, RETRY_AFTER};
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers};

    use super::*;

    const ALMOST_ONE: f64 = 1.0 - f64::EPSILON;

    #[test]
    fn delays_are_random_up_to_a_limit_that_doubles() {
        // attempt, base, max, Retry-After, random, expected delay; all times in ms
        for (attempt, base, max, retry_after, random, expected) in [
            (1, 1000, 30_000, 0, 0.0, 0),
            (3, 1000, 30_000, 0, 0.0, 0),
            (1, 1000, 30_000, 0, 0.25, 250),
            (2, 1000, 30_000, 0, 0.25, 500),
            (3, 1000, 30_000, 0, 0.25, 1000),
            (1, 1000, 30_000, 0, ALMOST_ONE, 1000),
            (2, 1000, 30_000, 0, ALMOST_ONE, 2000),
            (3, 1000, 30_000, 0, ALMOST_ONE, 4000),
            (5, 1000, 30_000, 0, ALMOST_ONE, 16_000),
            (6, 1000, 30_000, 0, ALMOST_ONE, 30_000),
            (u32::MAX, 1000, 30_000, 0, ALMOST_ONE, 30_000),
            (1, 100, 300, 0, ALMOST_ONE, 100),
            (2, 100, 300, 0, ALMOST_ONE, 200),
            (3, 100, 300, 0, ALMOST_ONE, 300),
            // Retry-After below the limit: the random part is added to it
            (1, 1000, 30_000, 3000, 0.0, 3000),
            (3, 1000, 30_000, 3000, 0.0, 3000),
            (1, 1000, 30_000, 3000, 0.5, 3500),
            (2, 1000, 30_000, 3000, 0.5, 4000),
            (3, 1000, 30_000, 3000, 0.5, 5000),
            (3, 1000, 30_000, 3000, ALMOST_ONE, 7000),
            // Only the room below the limit is left for the random part
            (1, 1000, 10_000, 9000, 0.5, 9500),
            (2, 1000, 10_000, 9000, 0.5, 9500),
            (2, 1000, 10_000, 9000, ALMOST_ONE, 10_000),
            // At the limit
            (1, 1000, 10_000, 10_000, 0.0, 10_000),
            (3, 1000, 10_000, 10_000, ALMOST_ONE, 10_000),
            // Above the limit: the random part is subtracted from the limit
            (1, 1000, 10_000, 3_600_000, 0.0, 10_000),
            (1, 1000, 10_000, 3_600_000, 0.5, 9500),
            (2, 1000, 10_000, 3_600_000, 0.5, 9000),
            (3, 1000, 10_000, 3_600_000, 0.5, 8000),
            (1, 10_000, 10_000, 3_600_000, ALMOST_ONE, 5000),
            (3, 10_000, 10_000, 3_600_000, ALMOST_ONE, 5000),
        ] {
            let ms = Duration::from_millis;
            let delay = retry_delay(attempt, ms(base), ms(max), ms(retry_after), random);
            assert_eq!(
                (delay.as_secs_f64() * 1000.0).round() as u64,
                expected,
                "attempt {attempt}, base {base}, max {max}, Retry-After {retry_after}, random {random}"
            );
        }
    }

    #[test]
    fn the_longest_durations_do_not_overflow() {
        for retry_after in [
            Duration::ZERO,
            Duration::from_secs(u64::MAX / 2 - 1),
            Duration::MAX,
        ] {
            for random in [0.0, ALMOST_ONE] {
                retry_delay(40, Duration::MAX, Duration::MAX, retry_after, random);
            }
        }
    }

    #[test]
    fn reads_retry_after_as_seconds_or_a_date() {
        // 2026-01-01T00:00:00Z
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_767_225_600);
        let read = |status: u16, value: &str| {
            let headers =
                HeaderMap::from_iter([(RETRY_AFTER, HeaderValue::from_str(value).unwrap())]);
            retry_after(StatusCode::from_u16(status).unwrap(), &headers, now).as_secs()
        };
        for status in [429, 503] {
            for (value, seconds) in [
                ("0", 0),
                ("3", 3),
                (" 3 ", 3),
                ("99999999999999999999999", u64::MAX),
                ("Thu, 01 Jan 2026 00:00:05 GMT", 5),
                ("Wed, 31 Dec 2025 23:59:00 GMT", 0),
                ("", 0),
                ("soon", 0),
                ("-3", 0),
                ("+3", 0),
                ("1.5", 0),
            ] {
                assert_eq!(read(status, value), seconds, "{status} {value:?}");
            }
            let status = StatusCode::from_u16(status).unwrap();
            assert_eq!(retry_after(status, &HeaderMap::new(), now), Duration::ZERO);
        }
        for status in [200, 500, 502, 504] {
            assert_eq!(read(status, "3"), 0, "{status}");
        }
    }

    #[tokio::test]
    async fn requests_that_are_always_safe_to_repeat_are_retried_whatever_the_method() {
        let policy = RetryPolicy {
            max_retries: 3,
            base_delay: Duration::ZERO,
            max_delay: Duration::ZERO,
            retry_non_idempotent: false,
        };
        let http = reqwest::Client::new();
        for (status, always, expected) in [
            (503, true, 4),
            (503, false, 1),
            (500, true, 1),
            (400, true, 1),
        ] {
            let server = MockServer::start().await;
            Mock::given(matchers::any())
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
            let result = policy
                .send(&Method::POST, always, || http.post(server.uri()))
                .await;
            assert!(matches!(result, Ok((answer, ..)) if answer == status));
            let requests = server.received_requests().await.unwrap();
            assert_eq!(requests.len(), expected, "{status}, always: {always}");
        }
    }
}
