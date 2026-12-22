use reqwest::StatusCode;

/// Errors returned by the client.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The client could not be configured, for example because of a bad base URL.
    #[error("invalid client configuration: {0}")]
    Config(String),

    /// An access token could not be obtained.
    #[error("authentication failed: {message}")]
    Auth {
        /// Message returned by Keez, or a description of the transport failure.
        message: String,
        /// HTTP status, if Keez answered.
        status: Option<StatusCode>,
        /// Underlying transport error, if any.
        #[source]
        source: Option<reqwest::Error>,
    },

    /// An API request failed.
    #[error("failed to {operation}: {message}")]
    Api {
        /// What the client was doing, e.g. `create invoice`.
        operation: &'static str,
        /// Message returned by Keez, or a description of the transport failure.
        message: String,
        /// HTTP status, if Keez answered.
        status: Option<StatusCode>,
        /// Underlying transport error, if any.
        #[source]
        source: Option<reqwest::Error>,
    },

    /// Keez accepted the request, but its response could not be understood.
    ///
    /// The operation may have taken effect, so do not blindly repeat it.
    #[error("failed to {operation}: unexpected response: {source}")]
    Decode {
        /// What the client was doing, e.g. `create invoice`.
        operation: &'static str,
        /// Underlying JSON error.
        #[source]
        source: serde_json::Error,
    },
}

impl Error {
    /// HTTP status returned by Keez, if the request got that far.
    pub fn status(&self) -> Option<StatusCode> {
        match self {
            Self::Auth { status, .. } | Self::Api { status, .. } => *status,
            Self::Config(_) | Self::Decode { .. } => None,
        }
    }
}
