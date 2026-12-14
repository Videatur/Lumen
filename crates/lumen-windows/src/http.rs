//! A tiny blocking HTTPS `GET` on `WinHTTP`: no extra dependency, the
//! system's TLS stack, certificate store and proxy settings.

use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use lumen_core::platform::HttpClient;
use lumen_core::{Error, Result};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_OPTION_DECOMPRESSION, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_RETRY_AFTER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::com::win_err;

/// Resolve, connect, send and receive timeouts.
const TIMEOUT_MS: i32 = 10_000;
/// Answers larger than this are refused.
const MAX_BODY: usize = 8 << 20;
/// `WINHTTP_DECOMPRESSION_FLAG_GZIP`. Deflate is not asked: `WinHTTP`
/// fails to read some deflate answers (Open-Meteo's zlib streams end
/// `WinHttpReadData` with `E_ABORT`), while gzip is read everywhere.
const DECOMPRESSION_GZIP: u32 = 1;

/// Blocking HTTPS client on `WinHTTP`.
///
/// All requests share one session, so `WinHTTP` keeps connections alive
/// and reuses them: a new TLS connection costs 400–700 ms, a request on
/// an open one ~150 ms. Answers are asked compressed (gzip).
#[derive(Debug, Default, Clone, Copy)]
pub struct WinHttpClient;

/// A `WinHTTP` handle closed on drop.
struct Handle(*mut c_void);

// SAFETY: WinHTTP handles may be used from any thread; the session and
// connection handles are shared read-only and closed only on drop.
unsafe impl Send for Handle {}
// SAFETY: see above.
unsafe impl Sync for Handle {}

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

/// The session of the process and its connection handles by host (they
/// hold no socket: `WinHTTP` pools the connections per session).
struct Shared {
    connections: Mutex<HashMap<String, Arc<Handle>>>,
    // Declared last: dropped after the connections.
    session: Handle,
}

static SHARED: Mutex<Option<Arc<Shared>>> = Mutex::new(None);

fn shared() -> Result<Arc<Shared>> {
    let mut slot = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(shared) = slot.as_ref() {
        return Ok(shared.clone());
    }
    // Wikimedia asks every client to name itself and how to reach it:
    // https://meta.wikimedia.org/wiki/User-Agent_policy
    let agent = HSTRING::from(concat!(
        "Lumen/",
        env!("CARGO_PKG_VERSION"),
        " (Windows desktop launcher; videatur@tuta.io)"
    ));
    // SAFETY: `agent` is a NUL-terminated wide string that outlives the
    // call; the option buffer is a `u32`, as the option requires.
    let session = unsafe {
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
        if let Err(err) = WinHttpSetOption(
            Some(session.0),
            WINHTTP_OPTION_DECOMPRESSION,
            Some(&DECOMPRESSION_GZIP.to_ne_bytes()),
        ) {
            log::warn!("WinHTTP decompression unavailable: {err}");
        }
        session
    };
    let shared = Arc::new(Shared {
        connections: Mutex::default(),
        session,
    });
    *slot = Some(shared.clone());
    Ok(shared)
}

impl Shared {
    /// The connection handle of `host`, created once.
    fn connection(&self, host: &str) -> Result<Arc<Handle>> {
        let mut connections = self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(connection) = connections.get(host) {
            return Ok(connection.clone());
        }
        let wide = HSTRING::from(host);
        // SAFETY: the session handle is valid while `self` lives; `wide`
        // outlives the call.
        let connection = Arc::new(Handle::new(
            unsafe { WinHttpConnect(self.session.0, &wide, INTERNET_DEFAULT_HTTPS_PORT, 0) },
            "WinHttpConnect",
        )?);
        connections.insert(host.to_owned(), connection.clone());
        Ok(connection)
    }
}

/// A request whose response was received with a 2xx status. It keeps its
/// connection handle and the session alive.
struct Response {
    request: Handle,
    _connection: Arc<Handle>,
    _shared: Arc<Shared>,
}

/// `url` without its query and fragment, for error messages: the query
/// can hold the text being translated, an e-mail or an API key, which stay
/// out of the log and of the panels that show errors.
fn without_query(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or_default().to_owned()
}

/// Sends `method` with `body` to `url` and receives the response headers.
fn send(method: PCWSTR, url: &str, extra: &[(&str, &str)], body: &[u8]) -> Result<Response> {
    if extra
        .iter()
        .any(|(name, value)| [name, value].iter().any(|t| t.contains(['\r', '\n'])))
    {
        return Err(Error::Platform("invalid HTTP header".into()));
    }
    let rest = url.strip_prefix("https://").ok_or_else(|| {
        Error::Platform(format!(
            "only https URLs are supported: {}",
            without_query(url)
        ))
    })?;
    let (host, path) = rest.find('/').map_or((rest, "/"), |i| rest.split_at(i));
    let path = HSTRING::from(path);
    let shared = shared()?;
    let connection = shared.connection(host)?;

    // SAFETY: every string is a NUL-terminated wide string that outlives
    // the calls; the connection handle is valid while `connection` lives,
    // and the request handle until `request` is dropped.
    unsafe {
        let request = Handle::new(
            WinHttpOpenRequest(
                connection.0,
                method,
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
        let length = u32::try_from(body.len()).map_err(|_| {
            Error::Platform(format!("request too large for {}", without_query(url)))
        })?;
        let optional = (!body.is_empty()).then(|| body.as_ptr().cast::<c_void>());
        WinHttpSendRequest(request.0, Some(&headers), optional, length, length, 0)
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
                url: without_query(url),
                retry_after: retry_after(request.0),
            });
        }
        if !(200..300).contains(&status) {
            return Err(Error::Http {
                status: u16::try_from(status).unwrap_or(u16::MAX),
                url: without_query(url),
            });
        }
        Ok(Response {
            request,
            _connection: connection,
            _shared: shared,
        })
    }
}

impl HttpClient for WinHttpClient {
    fn get(&self, url: &str) -> Result<Vec<u8>> {
        self.get_with_headers(url, &[])
    }

    fn get_with_headers(&self, url: &str, extra: &[(&str, &str)]) -> Result<Vec<u8>> {
        read_body(&send(w!("GET"), url, extra, &[])?, url)
    }

    fn post(&self, url: &str, extra: &[(&str, &str)], body: &[u8]) -> Result<Vec<u8>> {
        read_body(&send(w!("POST"), url, extra, body)?, url)
    }

    /// Opens a connection to the host of `url` with a `HEAD` request, so
    /// that the next request reuses it.
    fn warm_up(&self, url: &str, headers: &[(&str, &str)]) {
        if let Err(err) = send(w!("HEAD"), url, headers, &[]) {
            log::debug!("warm-up of {}: {err}", without_query(url));
        }
    }
}

/// The body of `response`, read to the end.
fn read_body(response: &Response, url: &str) -> Result<Vec<u8>> {
    // Read to the end: only then does the connection go back to the
    // pool for the next request.
    let mut body = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let mut read = 0u32;
        // SAFETY: the request handle is valid while `response` lives;
        // `chunk` is writable for its length.
        unsafe {
            WinHttpReadData(
                response.request.0,
                chunk.as_mut_ptr().cast(),
                u32::try_from(chunk.len()).unwrap_or(u32::MAX),
                &raw mut read,
            )
        }
        .map_err(|e| win_err("WinHttpReadData", &e))?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read as usize]);
        if body.len() > MAX_BODY {
            return Err(Error::Platform(format!(
                "answer too large from {}",
                without_query(url)
            )));
        }
    }
    Ok(body)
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

    #[test]
    fn errors_leave_out_the_query() {
        assert_eq!(
            without_query("https://api.mymemory.translated.net/get?q=segreto&de=a%40b.it"),
            "https://api.mymemory.translated.net/get"
        );
        assert_eq!(without_query("https://a.b/c#x"), "https://a.b/c");
        assert_eq!(without_query("https://a.b/"), "https://a.b/");
    }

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

    /// Asks the real Open-Meteo, whose deflate answers `WinHTTP` fails
    /// to read: `cargo test -p lumen-windows open_meteo -- --ignored`.
    #[test]
    #[ignore = "needs the network"]
    fn open_meteo_answer_is_read() {
        let url =
            "https://geocoding-api.open-meteo.com/v1/search?name=caltagirone&count=1&format=json";
        let body = WinHttpClient.get(url).expect("Open-Meteo answer");
        assert!(body.starts_with(b"{"), "{}", String::from_utf8_lossy(&body));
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
