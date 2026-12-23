//! Checks on what the caller passes in, made before any request is sent.

use crate::Error;

/// Accepts any ID that is not blank. For IDs sent in a request body.
pub(crate) fn require_id<'a>(id: &'a str, label: &str) -> Result<&'a str, Error> {
    if id.trim().is_empty() {
        return Err(invalid_id(id, label));
    }
    Ok(id)
}

/// Accepts an ID that stays a single path segment. For IDs sent in a URL.
///
/// Encoding a slash is not enough: Keez decodes `%2F` and resolves `..` before
/// routing. The `url` crate drops tabs and line breaks, so an ID with one would
/// silently become another ID, or even a dot segment.
pub(crate) fn path_id<'a>(id: &'a str, label: &str) -> Result<&'a str, Error> {
    let id = require_id(id, label)?;
    if matches!(id, "." | "..") || id.contains(['/', '\\', '\t', '\n', '\r']) {
        return Err(invalid_id(id, label));
    }
    Ok(id)
}

fn invalid_id(id: &str, label: &str) -> Error {
    Error::validation(format!("Invalid {label}: {id:?}"))
}

/// Catches missing, blank and obviously wrong recipients. Not a full format check.
pub(crate) fn require_email(email: &str, field: &str) -> Result<(), Error> {
    if !email.contains('@') {
        return Err(Error::validation(format!(
            "Invalid \"{field}\" recipient: expected an email address"
        )));
    }
    Ok(())
}

/// Collects everything wrong with an input, to report it all at once.
#[derive(Default)]
pub(crate) struct Problems(Vec<String>);

impl Problems {
    pub fn push(&mut self, problem: impl Into<String>) {
        self.0.push(problem.into());
    }

    /// Fails if there are any problems. `subject` is what has them, e.g. `invoice`.
    pub fn into_result(self, subject: &str) -> Result<(), Error> {
        if self.0.is_empty() {
            return Ok(());
        }
        Err(Error::Validation {
            message: format!("Invalid {subject}: {}", self.0.join("; ")),
            problems: self.0,
        })
    }
}
