//! Small helpers.

use std::fmt::Write as _;

/// Percent-encodes `input` for use in a URL query component (RFC 3986
/// unreserved characters are kept, everything else is `%XX` over UTF-8).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            // Writing to a String cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// True for a path the shell would reach over the network
/// (`\\server\share`), or a device path. Lumen never reads one by itself
/// (to check it exists, draw its icon or preview it), only when the user
/// opens it: merely reading it sends the user's NTLM credentials to the
/// server it names.
pub fn is_remote_path(path: &str) -> bool {
    path.starts_with(r"\\") || path.starts_with("//")
}

/// Heuristic used to decide whether a query is a URL the user wants to open.
pub fn as_url(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    if text.contains(char::is_whitespace) {
        return None;
    }
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Some(text.to_owned());
    }
    if lower.starts_with("www.") && text.len() > 4 && text[4..].contains('.') {
        return Some(format!("https://{text}"));
    }
    None
}

/// Whether two characters are equal ignoring case (any script; the Greek
/// final sigma is a sigma).
fn same_letter(a: char, b: char) -> bool {
    let fold = |c: char| if c == 'ς' { 'σ' } else { c };
    a == b || a.to_lowercase().map(fold).eq(b.to_lowercase().map(fold))
}

/// `text` without the leading word `word` (any case), if it starts with it
/// as a whole word.
pub(crate) fn strip_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let mut chars = text.char_indices();
    for expected in word.chars() {
        let (_, c) = chars.next()?;
        if !same_letter(c, expected) {
            return None;
        }
    }
    let rest = chars.next().map_or("", |(i, _)| &text[i..]);
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim_start())
}

/// `text` without the trailing word `word` (any case), if it ends with it
/// as a whole word after something else.
pub(crate) fn strip_suffix_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let mut chars = text.char_indices().rev();
    let mut start = text.len();
    for expected in word.chars().rev() {
        let (i, c) = chars.next()?;
        if !same_letter(c, expected) {
            return None;
        }
        start = i;
    }
    let rest = &text[..start];
    rest.ends_with(char::is_whitespace).then(|| rest.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_paths() {
        assert!(is_remote_path(r"\\server\share\x.txt"));
        assert!(is_remote_path(r"\\?\UNC\server\share"));
        assert!(is_remote_path("//server/share"));
        assert!(!is_remote_path(r"C:\Users\x.txt"));
    }

    #[test]
    fn encodes() {
        assert_eq!(percent_encode("a b&c"), "a%20b%26c");
        assert_eq!(percent_encode("città"), "citt%C3%A0");
        assert_eq!(percent_encode(r"C:\Users"), "C%3A%5CUsers");
    }

    #[test]
    fn detects_urls() {
        assert_eq!(
            as_url("https://gpui.rs").as_deref(),
            Some("https://gpui.rs")
        );
        assert_eq!(
            as_url("www.rust-lang.org").as_deref(),
            Some("https://www.rust-lang.org")
        );
        assert_eq!(as_url("www."), None);
        assert_eq!(as_url("hello world"), None);
        assert_eq!(as_url("notepad"), None);
    }
}
