//! A tiny blocking HTTPS `GET` on `WinHTTP`: no extra dependency, the
//! system's TLS stack, certificate store and proxy settings.

use std::ffi::c_void;
use std::fmt::Write as _;

use lumen_core::platform::HttpClient;
use lumen_core::{Error, Result};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_RETRY_AFTER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::com::win_err;

/// Resolve, connect, send and receive timeouts.
const TIMEOUT_MS: i32 = 10_000;
/// Answers larger than this are refused.
const MAX_BODY: usize = 8 << 20;

/// Blocking HTTPS client on `WinHTTP`.
#[derive(Debug, Default, Clone, Copy)]
pub struct WinHttpClient;

/// A `WinHTTP` handle closed on drop.
struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void, context: &str) -> Result<Self> {
        if raw.is_null() {
            Err(win_err(context, &windows::core::Error::from_thread()))
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by WinHTTP and is closed once.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

impl HttpClient for WinHttpClient {
    fn get(&self, url: &str) -> Result<Vec<u8>> {
        self.get_with_headers(url, &[])
    }

    fn get_with_headers(&self, url: &str, extra: &[(&str, &str)]) -> Result<Vec<u8>> {
        if extra
            .iter()
            .any(|(name, value)| [name, value].iter().any(|t| t.contains(['\r', '\n'])))
        {
            return Err(Error::Platform("invalid HTTP header".into()));
        }
        let rest = url
            .strip_prefix("https://")
            .ok_or_else(|| Error::Platform(format!("only https URLs are supported: {url}")))?;
        let (host, path) = rest.find('/').map_or((rest, "/"), |i| rest.split_at(i));
        // Wikimedia asks every client to name itself and how to reach it:
        // https://meta.wikimedia.org/wiki/User-Agent_policy
        let agent = HSTRING::from(concat!(
            "Lumen/",
            env!("CARGO_PKG_VERSION"),
            " (Windows desktop launcher; videatur@tuta.io)"
        ));
        let host = HSTRING::from(host);
        let path = HSTRING::from(path);

        // SAFETY: every string is a NUL-terminated wide string
        // that outlives the calls; handles are valid until their `Handle`
        // is dropped, children before parents (reverse declaration order).
        unsafe {
            let session = Handle::new(
                WinHttpOpen(
                    &agent,
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    0,
                ),
                "WinHttpOpen",
            )?;
            WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)
                .map_err(|e| win_err("WinHttpSetTimeouts", &e))?;
            let connection = Handle::new(
                WinHttpConnect(session.0, &host, INTERNET_DEFAULT_HTTPS_PORT, 0),
                "WinHttpConnect",
            )?;
            let request = Handle::new(
                WinHttpOpenRequest(
                    connection.0,
                    w!("GET"),
                    &path,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    std::ptr::null(),
                    WINHTTP_FLAG_SECURE,
                ),
                "WinHttpOpenRequest",
            )?;
            let mut headers = String::from("Accept: application/json\r\n");
            for (name, value) in extra {
                let _ = write!(headers, "{name}: {value}\r\n");
            }
            let headers: Vec<u16> = headers.encode_utf16().collect();
            WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0)
                .map_err(|e| win_err("WinHttpSendRequest", &e))?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut())
                .map_err(|e| win_err("WinHttpReceiveResponse", &e))?;

            let mut status = 0u32;
            let mut size = u32::try_from(size_of::<u32>()).unwrap_or(4);
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&raw mut status).cast()),
                &raw mut size,
                std::ptr::null_mut(),
            )
            .map_err(|e| win_err("WinHttpQueryHeaders", &e))?;
            if status == 429 {
                return Err(Error::TooManyRequests {
                    url: url.to_owned(),
                    retry_after: retry_after(request.0),
                });
            }
            if !(200..300).contains(&status) {
                return Err(Error::Http {
                    status: u16::try_from(status).unwrap_or(u16::MAX),
                    url: url.to_owned(),
                });
            }

            let mut body = Vec::new();
            let mut chunk = vec![0u8; 64 * 1024];
            loop {
                let mut read = 0u32;
                WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    u32::try_from(chunk.len()).unwrap_or(u32::MAX),
                    &raw mut read,
                )
                .map_err(|e| win_err("WinHttpReadData", &e))?;
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..read as usize]);
                if body.len() > MAX_BODY {
                    return Err(Error::Platform(format!("answer too large from {url}")));
                }
            }
            Ok(body)
        }
    }
}

/// The `Retry-After` of an answer in seconds (an HTTP date is left out).
///
/// # Safety
///
/// `request` must be a request handle whose response was received.
unsafe fn retry_after(request: *mut c_void) -> Option<std::time::Duration> {
    let mut seconds = 0u32;
    let mut size = u32::try_from(size_of::<u32>()).unwrap_or(4);
    // SAFETY: the handle is valid (see above); the buffer is a `u32` and
    // `size` its size, as `WINHTTP_QUERY_FLAG_NUMBER` requires.
    unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_RETRY_AFTER | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut seconds).cast()),
            &raw mut size,
            std::ptr::null_mut(),
        )
    }
    .ok()
    .map(|()| std::time::Duration::from_secs(seconds.into()))
}

#[cfg(test)]
mod tests {
    use lumen_core::dictionary::{self, DictionaryService};
    use lumen_core::i18n::{Lang, scoped};
    use lumen_core::wiki::{Lookup, WikiService};

    use super::*;

    /// Asks the real Wikipedia and Wikidata: `cargo test -- --ignored`.
    #[test]
    #[ignore = "needs the network"]
    fn wikipedia_article_with_facts() {
        let _it = scoped(Lang::It);
        let Lookup::Ready(article) = WikiService::default().fetch(&WinHttpClient, "Bugatti Veyron")
        else {
            panic!("no article");
        };
        println!("{article:#?}");
        assert_eq!(article.title, "Bugatti Veyron");
        assert!(article.thumbnail.is_some());
        assert!(article.facts.iter().any(|f| f.value.ends_with(" kg")));
    }

    /// Asks the real Wiktionaries: `cargo test -p lumen-windows wiktionary
    /// -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the network"]
    fn wiktionary_definitions() {
        for (lang, word, english) in [
            (Lang::It, "casa", false),
            (Lang::It, "albero", false),
            (Lang::It, "house", true),
            (Lang::En, "house", false),
            (Lang::De, "haus", false),
            (Lang::Fr, "maison", false),
            (Lang::Es, "casa", false),
            (Lang::Pt, "casa", false),
            (Lang::Nl, "huis", false),
            (Lang::Pl, "dom", false),
            (Lang::Sv, "hus", true),
        ] {
            let _lang = scoped(lang);
            let started = std::time::Instant::now();
            let lookup = DictionaryService::default().fetch(&WinHttpClient, word);
            let dictionary::Lookup::Ready(definition) = lookup else {
                panic!("{lang:?} {word}: {lookup:?}");
            };
            println!(
                "{lang:?} {word} ({} ms): {} — {}",
                started.elapsed().as_millis(),
                definition.entries[0].part_of_speech,
                definition.summary()
            );
            assert_eq!(definition.in_english, english, "{lang:?} {word}");
            assert!(!definition.summary().contains("{{"), "{lang:?} {word}");
        }
        let _it = scoped(Lang::It);
        assert_eq!(
            DictionaryService::default().fetch(&WinHttpClient, "xqzzyplorf"),
            dictionary::Lookup::NotFound
        );
    }
}
