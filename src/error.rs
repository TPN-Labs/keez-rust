use reqwest::StatusCode;
use serde_json::Value;

/// Characters of an unusable body that are shown in the error message.
const MAX_SHOWN_BODY: usize = 200;

/// Errors returned by the client.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Input rejected by the client, before any request was sent.
    #[error("{message}")]
    Validation {
        /// Everything wrong with the input, in one text.
        message: String,
        /// Everything wrong with the input, one entry per problem.
        problems: Vec<String>,
    },

    /// An access token could not be obtained.
    #[error("Authentication failed: {message}")]
    Auth {
        /// Message returned by Keez, or a description of the transport failure.
        message: String,
        /// HTTP status, if Keez answered.
        status: Option<StatusCode>,
        /// Underlying transport error, if any. Not set for the calls that were waiting for a
        /// token requested by another one: their `message` includes its causes instead.
        source: Option<reqwest::Error>,
    },

    /// Keez rejected a request, the request could not be sent at all, or a PDF
    /// download was answered with something else.
    ///
    /// If a create method fails with a 2xx status, Keez accepted the request, but its answer
    /// lacks the ID of what it created. Do not repeat such a request: it would create a second
    /// one.
    #[error(transparent)]
    Api(Box<ApiError>),

    /// No complete response was received, e.g. because of a timeout or a lost
    /// connection.
    ///
    /// Keez may still have applied the request, so check before repeating a write.
    #[error("{message}")]
    Network {
        /// Method that failed, e.g. `invoices.create`.
        operation: &'static str,
        /// What failed and why.
        message: String,
        /// HTTP status, if the connection was lost after it had arrived.
        status: Option<StatusCode>,
        /// Underlying transport error.
        source: reqwest::Error,
    },

    /// Keez accepted the request, but its response could not be understood.
    ///
    /// The operation may have taken effect, so do not blindly repeat it.
    #[error("{message}")]
    Decode {
        /// Method that failed, e.g. `invoices.create`.
        operation: &'static str,
        /// What failed and why.
        message: String,
        /// HTTP status of the response.
        status: StatusCode,
        /// Underlying JSON error.
        source: serde_json::Error,
    },
}

impl Error {
    /// A validation error with a single problem.
    pub(crate) fn validation(message: String) -> Self {
        Self::Validation {
            problems: vec![message.clone()],
            message,
        }
    }

    /// HTTP status returned by Keez, if the request got that far.
    pub fn status(&self) -> Option<StatusCode> {
        match self {
            Self::Validation { .. } => None,
            Self::Auth { status, .. } | Self::Network { status, .. } => *status,
            Self::Api(error) => error.status,
            Self::Decode { status, .. } => Some(*status),
        }
    }

    /// Method whose request failed, e.g. `invoices.create`.
    ///
    /// `None` for validation and authentication errors.
    pub fn operation(&self) -> Option<&'static str> {
        match self {
            Self::Validation { .. } | Self::Auth { .. } => None,
            Self::Api(error) => Some(error.operation),
            Self::Network { operation, .. } | Self::Decode { operation, .. } => Some(operation),
        }
    }

    /// Everything wrong with the input. Empty unless this is a validation error.
    pub fn problems(&self) -> &[String] {
        match self {
            Self::Validation { problems, .. } => problems,
            _ => &[],
        }
    }
}

/// A request that Keez rejected or did not answer with what was asked for.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
#[non_exhaustive]
pub struct ApiError {
    /// Method that failed, e.g. `invoices.create`.
    pub operation: &'static str,
    /// What failed and why.
    pub message: String,
    /// HTTP status. `None` if the request could not be sent.
    pub status: Option<StatusCode>,
    /// `Code` of the Keez error.
    pub code: Option<String>,
    /// `Id` of the Keez error. Quote it when contacting Keez support.
    pub error_id: Option<String>,
    /// `Moment` of the Keez error, as Keez sent it.
    pub moment: Option<String>,
    /// `errors` of the Keez error, without entries that have neither a code nor a message.
    pub details: Vec<ErrorDetail>,
    /// The whole body of the response: parsed if it is JSON, else its text.
    ///
    /// `None` if the request could not be sent, or a download is not a PDF.
    pub response_body: Option<Value>,
}

/// One entry of the `errors` list in a Keez error.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ErrorDetail {
    /// Code of the problem.
    pub code: Option<String>,
    /// Description of the problem.
    pub message: Option<String>,
}

impl ApiError {
    /// For an answer with an error status. `failure` starts the message.
    pub(crate) fn from_answer(
        operation: &'static str,
        failure: &str,
        status: StatusCode,
        body: &[u8],
    ) -> Self {
        let message = format!("{failure}: {}", answer_reason(status, body));
        Self::with_answer(operation, message, status, body)
    }

    /// For an answer that is described by `message`, whatever its status.
    pub(crate) fn with_answer(
        operation: &'static str,
        message: String,
        status: StatusCode,
        body: &[u8],
    ) -> Self {
        let decoded = body_text(body);
        // Proxies in front of Keez answer with other bodies, so no field is certain.
        let body: Value = serde_json::from_str(&decoded).unwrap_or_else(|_| decoded.into());
        Self {
            operation,
            message,
            status: Some(status),
            code: text(&body["Code"]),
            error_id: text(&body["Id"]),
            moment: text(&body["Moment"]),
            details: entries(&body).iter().filter_map(detail).collect(),
            response_body: Some(body),
        }
    }

    /// For a request that could not be built, so nothing was sent.
    pub(crate) fn not_sent(operation: &'static str, message: String) -> Self {
        Self {
            operation,
            message,
            status: None,
            code: None,
            error_id: None,
            moment: None,
            details: Vec::new(),
            response_body: None,
        }
    }

    /// For a successful answer whose body cannot be used. The message shows only
    /// the start of the body, which can be long.
    pub(crate) fn unusable_body(
        operation: &'static str,
        problem: String,
        status: StatusCode,
        body: &[u8],
    ) -> Self {
        let body = body_text(body);
        let shown = match body.char_indices().nth(MAX_SHOWN_BODY) {
            Some((end, _)) => format!("{}...", &body[..end]),
            None if body.is_empty() => "(empty body)".to_owned(),
            None => body,
        };
        let message = format!("{problem} (HTTP {}): {shown}", status.as_u16());
        Self {
            status: Some(status),
            ..Self::not_sent(operation, message)
        }
    }
}

fn entries(body: &Value) -> &[Value] {
    body["errors"].as_array().map_or(&[], Vec::as_slice)
}

/// Keez documents `Code` as a number but sends a string.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn detail(entry: &Value) -> Option<ErrorDetail> {
    let (code, message) = match entry {
        Value::String(message) => (None, Some(message.clone())),
        _ => (text(&entry["code"]), text(&entry["message"])),
    };
    (code.is_some() || message.is_some()).then_some(ErrorDetail { code, message })
}

/// The error followed by its causes, which reqwest leaves out of its own text.
pub(crate) fn with_causes(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text.push_str(&format!(": {error}"));
        cause = error.source();
    }
    text
}

/// Decodes a body leniently: JSON with a byte order mark or an invalid character
/// would otherwise not be parsed at all.
fn body_text(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    text.trim_start_matches('\u{feff}').to_owned()
}

/// Why Keez rejected a request: its `Message` and `errors`, else the body, else the status.
pub(crate) fn answer_reason(status: StatusCode, body: &[u8]) -> String {
    let text = body_text(body);
    let json: Value = serde_json::from_str(&text).unwrap_or_default();
    if let Some(message) = json["Message"].as_str().filter(|m| !m.trim().is_empty()) {
        return message_with_details(message, entries(&json));
    }
    match text.trim() {
        "" | "{}" | "[]" | "null" => status.to_string(),
        text => text.to_owned(),
    }
}

/// Keez usually repeats the `errors` in its `Message` ("Erori de validare;<reason>"),
/// so only the missing ones are added. Whole reasons are compared: "Linia 1" is
/// not in "Erori de validare;Linia 10".
fn message_with_details(message: &str, errors: &[Value]) -> String {
    let reasons = format!(";{message};");
    let missing: Vec<String> = errors
        .iter()
        .map(shown_detail)
        .filter(|detail| !detail.is_empty() && !reasons.contains(&format!(";{detail};")))
        .collect();
    if missing.is_empty() {
        return message.to_owned();
    }
    format!("{message}: {}", missing.join("; "))
}

/// An entry without a message is shown whole, so that no detail is lost.
fn shown_detail(entry: &Value) -> String {
    match (entry, &entry["message"]) {
        (_, Value::String(message)) if !message.trim().is_empty() => message.clone(),
        (Value::String(text), _) => text.clone(),
        (Value::Null, _) => String::new(),
        _ => entry.to_string(),
    }
}
