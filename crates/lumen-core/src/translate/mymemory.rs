//! `MyMemory`, keyless: <https://mymemory.translated.net/doc/spec.php>.
//!
//! A request carries at most 500 bytes of text, so longer texts are sent
//! a sentence group at a time.

use serde::Deserialize;
use serde_json::Value;

use super::{Failure, Language};
use crate::error::Error;
use crate::platform::HttpClient;
use crate::util::percent_encode;

pub(super) const HOST_URL: &str = "https://api.mymemory.translated.net/";
/// The service's limit for `q`, in UTF-8 bytes.
const MAX_BYTES: usize = 500;

pub(super) fn url(text: &str, source: &Language, target: &Language, email: &str) -> String {
    let mut url = format!(
        "{HOST_URL}get?q={}&langpair={}%7C{}",
        percent_encode(text),
        source.mymemory,
        target.mymemory
    );
    if !email.is_empty() {
        url.push_str("&de=");
        url.push_str(&percent_encode(email));
    }
    url
}

#[derive(Deserialize)]
struct Answer {
    #[serde(rename = "responseData")]
    data: Data,
    #[serde(rename = "responseStatus")]
    status: Value,
    #[serde(rename = "quotaFinished", default)]
    quota_finished: Option<bool>,
}

#[derive(Deserialize)]
struct Data {
    #[serde(rename = "translatedText")]
    text: Option<String>,
}

pub(super) fn parse(body: &[u8]) -> Result<String, Failure> {
    let answer: Answer = serde_json::from_slice(body)
        .map_err(|e| Error::Platform(format!("unexpected MyMemory answer: {e}")))?;
    // The status is a number or a string.
    let status = match &answer.status {
        Value::Number(n) => n.as_u64().unwrap_or(0),
        Value::String(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    };
    let text = answer.data.text.unwrap_or_default();
    if answer.quota_finished == Some(true) || status == 429 || text.starts_with("MYMEMORY WARNING")
    {
        return Err(Failure::LimitReached);
    }
    if status != 200 {
        return Err(Failure::Error(Error::Platform(format!(
            "MyMemory status {status}: {text}"
        ))));
    }
    Ok(unescape(&text))
}

pub(super) fn translate(
    http: &dyn HttpClient,
    email: &str,
    source: &Language,
    target: &Language,
    text: &str,
) -> Result<String, Failure> {
    let mut out = String::new();
    for chunk in chunks(text, MAX_BYTES) {
        let answer = match http.get(&url(chunk.trim(), source, target, email)) {
            Err(Error::TooManyRequests { .. }) => return Err(Failure::LimitReached),
            other => other?,
        };
        if !out.is_empty() {
            out.push(if chunk.starts_with('\n') { '\n' } else { ' ' });
        }
        out.push_str(&parse(&answer)?);
    }
    Ok(out)
}

/// `text` in pieces of at most `max` bytes, cut after a sentence or a
/// line where possible, otherwise between words.
pub(super) fn chunks(text: &str, max: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    while rest.len() > max {
        let mut end = max;
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let window = &rest[..end];
        let cut = window
            .rfind(['.', '!', '?', '\n', '。'])
            .map(|i| i + window[i..].chars().next().map_or(1, char::len_utf8))
            .filter(|&i| i > max / 3)
            .or_else(|| window.rfind(char::is_whitespace).filter(|&i| i > 0))
            .unwrap_or(end);
        out.push(rest[..cut].trim());
        rest = rest[cut..].trim_start_matches([' ', '\t']);
    }
    if !rest.trim().is_empty() {
        out.push(rest);
    }
    out
}

/// `MyMemory` escapes some characters as HTML entities (`&#39;`).
fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let decoded = rest.find(';').filter(|&end| end <= 10).and_then(|end| {
            let entity = &rest[1..end];
            let c = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => entity
                    .strip_prefix("#x")
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            }?;
            Some((c, end + 1))
        });
        if let Some((c, len)) = decoded {
            out.push(c);
            rest = &rest[len..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_are_decoded() {
        assert_eq!(unescape("l&#39;amore &amp; altro"), "l'amore & altro");
        assert_eq!(unescape("a &unknown; b & c"), "a &unknown; b & c");
        assert_eq!(unescape("&#x263A;"), "☺");
    }

    #[test]
    fn long_texts_are_cut_after_sentences() {
        let sentence = "Questa è una frase abbastanza lunga da riempire spazio. ";
        let text = sentence.repeat(20);
        let parts = chunks(&text, 500);
        assert!(parts.len() > 1);
        for part in &parts {
            assert!(part.len() <= 500, "{}", part.len());
            assert!(part.ends_with('.'), "{part:?}");
        }
        assert_eq!(parts.join(" "), text.trim());
        assert_eq!(chunks("ciao", 500), ["ciao"]);
        let word = "è".repeat(400);
        assert!(chunks(&word, 500).iter().all(|p| p.len() <= 500));
    }

    #[test]
    fn answers() {
        let ok = br#"{"responseData":{"translatedText":"Hello, how are you?","match":0.98},"quotaFinished":false,"responseStatus":200}"#;
        assert_eq!(parse(ok).ok().as_deref(), Some("Hello, how are you?"));
        let quota = br#"{"responseData":{"translatedText":"MYMEMORY WARNING: YOU USED ALL AVAILABLE FREE TRANSLATIONS FOR TODAY."},"quotaFinished":true,"responseStatus":"429"}"#;
        assert!(matches!(parse(quota), Err(Failure::LimitReached)));
        let bad = br#"{"responseData":{"translatedText":"INVALID LANGUAGE PAIR SPECIFIED"},"responseStatus":"403"}"#;
        assert!(matches!(parse(bad), Err(Failure::Error(_))));
    }
}
