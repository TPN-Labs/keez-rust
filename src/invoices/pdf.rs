use std::collections::HashMap;

use percent_encoding::percent_decode;
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_TYPE, HeaderMap, HeaderName};

use crate::Error;
use crate::client::Reply;

const MARKER: &[u8] = b"%PDF-";
/// PDF readers accept other bytes before the marker, as long as it is within this many bytes.
const MARKER_RANGE: usize = 1024;

/// An invoice as PDF. Returned by
/// [`InvoiceClient::download_pdf_file`](crate::InvoiceClient::download_pdf_file).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct InvoicePdfFile {
    /// File name sent by Keez, if any.
    ///
    /// Path separators, control characters and the characters Windows does not
    /// allow (`< > : " | ? *`) are replaced with `_`, and names that Windows
    /// reserves for devices (such as `NUL.pdf`) are prefixed with it. So it never
    /// contains a folder, a drive or a device, and is safe to append to a path.
    pub file_name: Option<String>,
    /// `Content-Type` as Keez sent it, if any.
    pub content_type: Option<String>,
    /// Content of the PDF.
    pub data: Vec<u8>,
}

impl InvoicePdfFile {
    /// Fails if the body is not a PDF.
    pub(crate) fn from_reply(reply: Reply) -> Result<Self, Error> {
        let content_type = header(&reply.headers, CONTENT_TYPE)
            .map(|value| String::from_utf8_lossy(value).into_owned());
        if !is_pdf(&reply.body, content_type.as_deref()) {
            return Err(reply.unusable("a body that is not a PDF"));
        }
        Ok(Self {
            file_name: header(&reply.headers, CONTENT_DISPOSITION).and_then(file_name),
            content_type,
            data: reply.body,
        })
    }
}

fn header(headers: &HeaderMap, name: HeaderName) -> Option<&[u8]> {
    headers.get(name).map(|value| value.as_bytes())
}

/// Either sign is enough, since a PDF can have a generic content type.
fn is_pdf(body: &[u8], content_type: Option<&str>) -> bool {
    let start = &body[..body.len().min(MARKER_RANGE)];
    let has_marker = start.windows(MARKER.len()).any(|bytes| bytes == MARKER);
    let media_type = content_type.and_then(|value| value.split(';').next());
    let is_labelled =
        media_type.is_some_and(|value| value.trim().eq_ignore_ascii_case("application/pdf"));
    !body.is_empty() && (has_marker || is_labelled)
}

/// The file name in a `Content-Disposition` header.
///
/// `filename*` (RFC 5987) is preferred over `filename`, since only it can
/// officially hold characters such as "ă".
fn file_name(header: &[u8]) -> Option<String> {
    let parameters = parameters(header);
    let name = |key: &str| parameters.get(key.as_bytes());
    name("filename*")
        .and_then(|value| decode_extended(value))
        .and_then(|name| safe_name(&name))
        .or_else(|| {
            let value = name("filename")?.clone();
            safe_name(&String::from_utf8(value).unwrap_or_else(|error| latin1(error.as_bytes())))
        })
}

/// The `name=value` parameters of a header, with lowercase names.
///
/// These are bytes because the encoding depends on the parameter.
fn parameters(header: &[u8]) -> HashMap<Vec<u8>, Vec<u8>> {
    let mut parameters = HashMap::new();
    let mut rest = header;
    while !rest.is_empty() {
        let (name, after) = split_before(rest, b"=;");
        rest = after;
        if let Some(value) = after.strip_prefix(b"=") {
            let value = value.trim_ascii_start();
            let (value, after) = quoted(value).unwrap_or_else(|| {
                let (value, after) = split_before(value, b";");
                // The quote is only still there if it is never closed.
                let value = value.strip_prefix(b"\"").unwrap_or(value);
                (value.trim_ascii().to_vec(), after)
            });
            parameters.insert(name.trim_ascii().to_ascii_lowercase(), value);
            rest = after;
        }
        let (_, separator) = split_before(rest, b";");
        rest = separator.get(1..).unwrap_or_default();
    }
    parameters
}

fn split_before<'a>(bytes: &'a [u8], separators: &[u8]) -> (&'a [u8], &'a [u8]) {
    let end = bytes.iter().position(|byte| separators.contains(byte));
    bytes.split_at(end.unwrap_or(bytes.len()))
}

/// Splits off the quoted string that `bytes` starts with, and resolves its escapes.
fn quoted(bytes: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let mut rest = bytes.strip_prefix(b"\"")?.iter();
    let mut value = Vec::new();
    loop {
        match rest.next()? {
            b'"' => return Some((value, rest.as_slice())),
            b'\\' => value.push(*rest.next()?),
            byte => value.push(*byte),
        }
    }
}

/// Decodes `charset'language'percent-encoded`.
fn decode_extended(value: &[u8]) -> Option<String> {
    let mut parts = value.splitn(3, |&byte| byte == b'\'');
    let (charset, _language, encoded) = (parts.next()?, parts.next()?, parts.next()?);
    let bytes: Vec<u8> = percent_decode(encoded).collect();
    if charset.eq_ignore_ascii_case(b"UTF-8") {
        String::from_utf8(bytes).ok()
    } else if charset.eq_ignore_ascii_case(b"ISO-8859-1") {
        Some(latin1(&bytes))
    } else {
        None
    }
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

/// Unsafe characters are replaced, not removed, so that a name like
/// "INV/12.pdf" stays readable.
fn safe_name(name: &str) -> Option<String> {
    let is_unsafe = |c: char| c.is_control() || r#"/\<>:"|?*"#.contains(c);
    let name = name.replace(is_unsafe, "_");
    let name = name.trim();
    // Windows drops trailing dots and spaces, so "..." is no name there either.
    if name.chars().all(|c| c == '.' || c.is_whitespace()) {
        return None;
    }
    let prefix = if is_windows_device(name) { "_" } else { "" };
    Some(format!("{prefix}{name}"))
}

/// Whether Windows opens a device instead of a file. It ignores the case and
/// everything after the first dot, so "nul.pdf" is one too.
fn is_windows_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    let stem = stem.trim_end().to_ascii_uppercase();
    let port = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || port.is_some_and(|port| {
        let mut chars = port.chars();
        matches!(chars.next(), Some('1'..='9' | '¹' | '²' | '³')) && chars.next().is_none()
    })
}
