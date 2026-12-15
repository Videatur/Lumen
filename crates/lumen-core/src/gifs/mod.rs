//! GIF search on GIPHY, like Raycast: `gifs gatti` (or `gifs` + <kbd>Tab</kbd>
//! then the words) shows the GIFs found in one grid across the window,
//! instead of the list and its panel; <kbd>Enter</kbd> pastes the selected
//! one where the user was, <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it.
//!
//! Only a keyword asks for GIFs (see [`parse_query`]): nothing typed
//! without one leaves the machine. GIFs come from GIPHY with the user's own
//! free key (`[gifs] giphy_key`, encrypted). Its terms are followed: the
//! answers are not cached beyond what is on screen, the results keep
//! GIPHY's order, "Powered by GIPHY" is shown, and the grid uses the small
//! `fixed_width` renditions.
//!
//! Requests are made by the UI on a background thread through
//! [`GifService::fetch`]; the synchronous provider only makes the row.

mod text;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub use text::{ATTRIBUTION, GifText, SECTION, of, text};

use crate::error::{Error, Result};
use crate::i18n;
use crate::platform::HttpClient;
use crate::secret::Secret;
use crate::util::{percent_encode, strip_word};
use crate::{Action, ItemKind, SearchItem, SystemCommand};

/// Words that ask for GIFs, in every language: `gifs gatti`, `gifs` +
/// <kbd>Tab</kbd>. Not `gif`, which stays the `.gif` file type.
pub const KEYWORDS: [&str; 2] = ["gifs", "giphy"];

/// Id of the row of `gifs gatti`.
pub const ROW_ID: &str = "gif:search";

/// GIFs asked for at a time: six rows of four.
pub const PAGE_SIZE: usize = 24;
/// No more GIFs are asked for past this, scrolling down.
pub const MAX_GIFS: usize = 120;
/// Without a `Retry-After`, a 429 pauses the requests this long.
const DEFAULT_PAUSE: Duration = Duration::from_mins(5);
/// What GIPHY may show: everything but `r`.
const RATING: &str = "pg-13";
const API: &str = "https://api.giphy.com/v1/gifs";

/// A GIF asked for with a keyword is the top hit, like the weather.
const TOP_SCORE: u32 = 10_000;

/// The `[gifs]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GifsConfig {
    /// GIF keywords are recognized.
    pub enabled: bool,
    /// Free GIPHY key (<https://developers.giphy.com/dashboard>); empty:
    /// the row asks for one. Encrypted in the file (see [`crate::secret`]).
    pub giphy_key: Secret,
}

impl Default for GifsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            giphy_key: Secret::default(),
        }
    }
}

/// GIFs asked for: the words, or nothing for GIPHY's trending ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GifQuery {
    /// The words as typed: "gatti"; empty for the trending GIFs.
    pub text: String,
}

impl GifQuery {
    /// The GIFs for `text` (typed after the GIF tag).
    pub fn new(text: &str) -> Self {
        Self {
            text: text.trim().to_owned(),
        }
    }

    /// Nothing typed: GIPHY's trending GIFs.
    pub fn is_trending(&self) -> bool {
        self.text.is_empty()
    }

    /// The same search, whatever the case and spaces.
    pub fn key(&self) -> String {
        self.text.to_lowercase()
    }

    /// The API request of the page starting at `offset`.
    pub fn url(&self, api_key: &str, offset: usize) -> String {
        let common = format!(
            "api_key={}&limit={PAGE_SIZE}&offset={offset}&rating={RATING}",
            percent_encode(api_key)
        );
        if self.is_trending() {
            format!("{API}/trending?{common}")
        } else {
            format!(
                "{API}/search?{common}&q={}&lang={}",
                percent_encode(&self.text),
                i18n::lang().code()
            )
        }
    }

    /// The search on giphy.com, opened when there is no key.
    pub fn web_url(&self) -> String {
        if self.is_trending() {
            "https://giphy.com/".to_owned()
        } else {
            format!(
                "https://giphy.com/search/{}",
                percent_encode(&self.text.replace(' ', "-"))
            )
        }
    }
}

/// The words of `raw` after a GIF keyword (`gifs gatti`), possibly empty
/// (`gifs`): what follows the GIF tag when <kbd>Tab</kbd> makes one.
pub fn split_keyword(raw: &str) -> Option<String> {
    let text = raw.trim();
    KEYWORDS
        .iter()
        .find_map(|k| strip_word(text, k))
        .map(|rest| rest.trim().to_owned())
}

/// The GIFs asked for by `raw`: a keyword then words (`gifs gatti`).
/// A keyword alone is not a search: <kbd>Tab</kbd> makes it the tag.
pub fn parse_query(raw: &str) -> Option<GifQuery> {
    let rest = split_keyword(raw)?;
    (!rest.is_empty()).then(|| GifQuery::new(&rest))
}

/// One picture of a GIF, in one size.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rendition {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

/// A GIF found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gif {
    /// GIPHY's id.
    pub id: String,
    /// "Happy Cat GIF by …", possibly empty.
    pub title: String,
    /// Its page on giphy.com.
    pub page_url: String,
    /// The first frame, 200 pixels wide: the grid.
    pub still: Rendition,
    /// The animation, 200 pixels wide (WebP when GIPHY has it): the
    /// selected cell.
    pub animated: Rendition,
    /// The GIF put on the clipboard: at most 5 MB, else the original.
    pub copy: Rendition,
}

impl Gif {
    /// The name of the copied file: the title (`Happy Cat GIF.gif`),
    /// without the characters Windows refuses, or the id.
    pub fn file_name(&self) -> String {
        let title = self.title.split(" GIF by ").next().unwrap_or_default();
        let clean: String = title
            .chars()
            .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
            .filter(|c| !c.is_control())
            .take(60)
            .collect();
        let clean = clean.trim().trim_end_matches('.');
        let stem = if clean.is_empty() { &self.id } else { clean };
        format!("{stem}.gif")
    }
}

/// A page of GIFs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    pub gifs: Vec<Gif>,
    /// Where the next page starts, if there is one within [`MAX_GIFS`].
    pub next_offset: Option<usize>,
}

/// Why a request failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Offline, or an unexpected answer.
    Unavailable,
    /// HTTP 401/403: the key is wrong or switched off.
    InvalidKey,
    /// HTTP 429: the hourly allowance is used up.
    RateLimited,
}

impl Failure {
    /// The message shown, in the active language.
    pub fn message(self) -> &'static str {
        let t = text();
        match self {
            Self::Unavailable => t.unavailable,
            Self::InvalidKey => t.invalid_key,
            Self::RateLimited => t.rate_limited,
        }
    }

    fn of(err: &Error) -> Self {
        match err {
            Error::TooManyRequests { .. } | Error::Http { status: 429, .. } => Self::RateLimited,
            Error::Http {
                status: 401 | 403, ..
            } => Self::InvalidKey,
            _ => Self::Unavailable,
        }
    }
}

/// Asks GIPHY, honouring its 429s. Nothing is cached: GIPHY's terms
/// forbid it. Cloning is cheap.
#[derive(Debug, Clone, Default)]
pub struct GifService {
    /// After a 429, no request is made before this.
    paused_until: Arc<Mutex<Option<Instant>>>,
}

impl GifService {
    /// Whether requests wait after a 429.
    pub fn is_paused(&self) -> bool {
        self.paused_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|until| Instant::now() < until)
    }

    /// Opens the connection to GIPHY while the words are being typed (see
    /// [`crate::platform::warm_up`]). Blocks: call it on a background thread.
    pub fn warm_up(&self, http: &dyn HttpClient) {
        crate::platform::warm_up(http, API, &[]);
    }

    /// The page of `query` starting at `offset`. Blocks: call it on a
    /// background thread.
    pub fn fetch(
        &self,
        http: &dyn HttpClient,
        api_key: &str,
        query: &GifQuery,
        offset: usize,
    ) -> std::result::Result<Page, Failure> {
        if self.is_paused() {
            return Err(Failure::RateLimited);
        }
        match http
            .get(&query.url(api_key, offset))
            .and_then(|body| parse_page(&body, offset))
        {
            Ok(page) => {
                log::info!(
                    "GIFs for {:?} from {offset}: {}",
                    query.text,
                    page.gifs.len()
                );
                Ok(page)
            }
            Err(err) => {
                self.pause_on(&err);
                // The URL holds the key: only its status is logged.
                log::warn!("GIFs for {:?}: {}", query.text, status_of(&err));
                Err(Failure::of(&err))
            }
        }
    }

    /// Honours a 429: no request until its `Retry-After` has passed.
    fn pause_on(&self, err: &Error) {
        let pause = match err {
            Error::TooManyRequests { retry_after, .. } => retry_after.unwrap_or(DEFAULT_PAUSE),
            Error::Http { status: 429, .. } => DEFAULT_PAUSE,
            _ => return,
        };
        *self
            .paused_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + pause);
    }
}

/// An error without the request's URL, which carries the key.
fn status_of(err: &Error) -> String {
    match err {
        Error::Http { status, .. } => format!("HTTP {status}"),
        Error::TooManyRequests { .. } => "HTTP 429".to_owned(),
        other => other.to_string().replace(API, "GIPHY"),
    }
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    data: Vec<RawGif>,
    #[serde(default)]
    pagination: Option<Pagination>,
}

#[derive(Deserialize)]
struct Pagination {
    #[serde(default)]
    total_count: Option<usize>,
    #[serde(default)]
    count: usize,
}

#[derive(Deserialize)]
struct RawGif {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    images: Images,
}

#[derive(Deserialize, Default)]
struct Images {
    fixed_width: Option<RawRendition>,
    fixed_width_still: Option<RawRendition>,
    downsized_medium: Option<RawRendition>,
    original: Option<RawRendition>,
}

/// GIPHY writes the numbers as strings.
#[derive(Deserialize)]
struct RawRendition {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    webp: Option<String>,
    #[serde(default)]
    width: Option<String>,
    #[serde(default)]
    height: Option<String>,
}

impl RawRendition {
    fn rendition(&self, webp: bool) -> Option<Rendition> {
        let url = if webp {
            self.webp
                .as_ref()
                .filter(|u| !u.is_empty())
                .or(self.url.as_ref())
        } else {
            self.url.as_ref()
        }?;
        if !url.starts_with("https://") {
            return None;
        }
        let number = |n: &Option<String>| n.as_deref().and_then(|n| n.parse().ok()).unwrap_or(0);
        Some(Rendition {
            url: url.clone(),
            width: number(&self.width),
            height: number(&self.height),
        })
    }
}

/// Reads GIPHY's answer to the page starting at `offset`.
pub fn parse_page(body: &[u8], offset: usize) -> Result<Page> {
    let answer: Answer = serde_json::from_slice(body)
        .map_err(|err| Error::Platform(format!("unexpected GIPHY answer: {err}")))?;
    let gifs: Vec<Gif> = answer.data.into_iter().filter_map(gif_of).collect();
    let count = answer.pagination.as_ref().map_or(gifs.len(), |p| p.count);
    let next = offset + count;
    let more = answer
        .pagination
        .as_ref()
        .and_then(|p| p.total_count)
        .is_none_or(|total| next < total);
    Ok(Page {
        next_offset: (count > 0 && more && next < MAX_GIFS).then_some(next),
        gifs,
    })
}

fn gif_of(raw: RawGif) -> Option<Gif> {
    let images = raw.images;
    let animated = images.fixed_width.as_ref()?.rendition(true)?;
    let still = images
        .fixed_width_still
        .as_ref()
        .and_then(|r| r.rendition(false))?;
    let copy = images
        .downsized_medium
        .as_ref()
        .and_then(|r| r.rendition(false))
        .or_else(|| images.original.as_ref().and_then(|r| r.rendition(false)))
        .or_else(|| images.fixed_width.as_ref().and_then(|r| r.rendition(false)))?;
    Some(Gif {
        id: raw.id,
        title: raw.title.trim().to_owned(),
        page_url: raw.url,
        still,
        animated,
        copy,
    })
}

/// The `HTML Format` of the clipboard for a picture at `url`: a header
/// with the byte offsets of the HTML and of its fragment, then the HTML.
pub fn html_clipboard(url: &str, alt: &str) -> String {
    let escape = |s: &str| {
        s.replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let fragment = format!(r#"<img src="{}" alt="{}">"#, escape(url), escape(alt));
    let before = "<html><body>\r\n<!--StartFragment-->";
    let after = "<!--EndFragment-->\r\n</body></html>";
    // Every offset has ten digits, so the header's length is known.
    let header = |a: usize, b: usize, c: usize, d: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n"
        )
    };
    let start_html = header(0, 0, 0, 0).len();
    let start_fragment = start_html + before.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = end_fragment + after.len();
    format!(
        "{}{before}{fragment}{after}",
        header(start_html, end_html, start_fragment, end_fragment)
    )
}

/// The row of `gifs gatti`: <kbd>Enter</kbd> opens the grid (the UI does
/// it; the action opens the search on giphy.com elsewhere). Without a key
/// the row asks for one.
pub fn row(query: &GifQuery, has_key: bool) -> SearchItem {
    let t = text();
    let (subtitle, action) = if has_key {
        (t.search, Action::OpenUrl(query.web_url()))
    } else {
        (t.no_key, Action::System(SystemCommand::LumenSettings))
    };
    SearchItem {
        id: ROW_ID.to_owned(),
        title: query.text.clone(),
        subtitle: subtitle.to_owned(),
        kind: ItemKind::Gif,
        action,
        secondary_action: None,
        score: TOP_SCORE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    const ANSWER: &str = r#"{
        "data": [
            {"id": "abc", "title": "Happy Cat GIF by Studio", "url": "https://giphy.com/gifs/abc",
             "images": {
                "fixed_width": {"url": "https://media.giphy.com/a/200w.gif", "webp": "https://media.giphy.com/a/200w.webp", "width": "200", "height": "150"},
                "fixed_width_still": {"url": "https://media.giphy.com/a/200w_s.gif", "width": "200", "height": "150"},
                "downsized_medium": {"url": "https://media.giphy.com/a/giphy.gif", "width": "480", "height": "360"}
             }},
            {"id": "nostill", "images": {"fixed_width": {"url": "https://x/y.gif"}}},
            {"id": "def", "title": "", "url": "https://giphy.com/gifs/def",
             "images": {
                "fixed_width": {"url": "https://media.giphy.com/d/200w.gif", "width": "200", "height": "100"},
                "fixed_width_still": {"url": "https://media.giphy.com/d/200w_s.gif", "width": "200", "height": "100"},
                "original": {"url": "https://media.giphy.com/d/giphy.gif", "width": "800", "height": "400"}
             }}
        ],
        "pagination": {"total_count": 30, "count": 3, "offset": 0},
        "meta": {"status": 200}
    }"#;

    #[test]
    fn keywords() {
        assert_eq!(split_keyword("gif"), None, "the .gif file type");
        assert_eq!(split_keyword("gif gatti"), None);
        assert_eq!(split_keyword("GIFS gatti"), Some("gatti".into()));
        assert_eq!(split_keyword("giphy happy cat "), Some("happy cat".into()));
        assert_eq!(split_keyword("gifs"), Some(String::new()));
        assert_eq!(split_keyword("foto gif"), None);
        assert_eq!(split_keyword("gifted"), None);
        assert_eq!(parse_query("gifs gatti"), Some(GifQuery::new("gatti")));
        assert_eq!(parse_query("gifs"), None);
    }

    #[test]
    fn urls() {
        let _it = scoped(Lang::It);
        let q = GifQuery::new("happy cat");
        assert_eq!(
            q.url("k", 24),
            "https://api.giphy.com/v1/gifs/search?api_key=k&limit=24&offset=24&rating=pg-13&q=happy%20cat&lang=it"
        );
        assert_eq!(
            GifQuery::new("").url("k", 0),
            "https://api.giphy.com/v1/gifs/trending?api_key=k&limit=24&offset=0&rating=pg-13"
        );
        assert_eq!(q.web_url(), "https://giphy.com/search/happy-cat");
    }

    #[test]
    fn reads_a_page() {
        let page = parse_page(ANSWER.as_bytes(), 0).unwrap();
        assert_eq!(page.gifs.len(), 2, "the GIF without a still is left out");
        let cat = &page.gifs[0];
        assert_eq!(cat.id, "abc");
        assert_eq!(cat.animated.url, "https://media.giphy.com/a/200w.webp");
        assert_eq!(cat.still.url, "https://media.giphy.com/a/200w_s.gif");
        assert_eq!((cat.still.width, cat.still.height), (200, 150));
        assert_eq!(cat.copy.url, "https://media.giphy.com/a/giphy.gif");
        assert_eq!(cat.file_name(), "Happy Cat.gif");
        let other = &page.gifs[1];
        assert_eq!(other.animated.url, "https://media.giphy.com/d/200w.gif");
        assert_eq!(other.copy.url, "https://media.giphy.com/d/giphy.gif");
        assert_eq!(other.file_name(), "def.gif");
        assert_eq!(page.next_offset, Some(3));
        let last = parse_page(ANSWER.as_bytes(), 27).unwrap();
        assert_eq!(last.next_offset, None, "30 in all");
        assert!(parse_page(b"<html>", 0).is_err());
    }

    #[test]
    fn file_names_are_safe() {
        let gif = Gif {
            id: "x1".into(),
            title: "What? <No> / way*".into(),
            page_url: String::new(),
            still: Rendition::default(),
            animated: Rendition::default(),
            copy: Rendition::default(),
        };
        assert_eq!(gif.file_name(), "What No  way.gif");
    }

    struct Fake(u16);

    impl HttpClient for Fake {
        fn get(&self, url: &str) -> Result<Vec<u8>> {
            Err(Error::Http {
                status: self.0,
                url: url.to_owned(),
            })
        }
    }

    #[test]
    fn failures_and_pause() {
        let service = GifService::default();
        let q = GifQuery::new("cat");
        assert_eq!(
            service.fetch(&Fake(403), "k", &q, 0),
            Err(Failure::InvalidKey)
        );
        assert!(!service.is_paused());
        assert_eq!(
            service.fetch(&Fake(429), "k", &q, 0),
            Err(Failure::RateLimited)
        );
        assert!(service.is_paused());
        assert_eq!(
            service.fetch(&Fake(200), "k", &q, 0),
            Err(Failure::RateLimited)
        );
        assert_eq!(
            status_of(&Error::Http {
                status: 500,
                url: "https://api.giphy.com/v1/gifs/search?api_key=SECRET".into()
            }),
            "HTTP 500"
        );
    }

    #[test]
    fn html_offsets() {
        let html = html_clipboard("https://m.giphy.com/a.gif?x=1&y=2", "A \"cat\"");
        let offset = |name: &str| -> usize {
            let at = html.find(name).unwrap() + name.len();
            html[at..at + 10].parse().unwrap()
        };
        let fragment = &html[offset("StartFragment:")..offset("EndFragment:")];
        assert_eq!(
            fragment,
            r#"<img src="https://m.giphy.com/a.gif?x=1&amp;y=2" alt="A &quot;cat&quot;">"#
        );
        assert!(html[offset("StartHTML:")..].starts_with("<html>"));
        assert_eq!(offset("EndHTML:"), html.len());
    }

    #[test]
    fn rows() {
        let _it = scoped(Lang::It);
        let q = GifQuery::new("gatti");
        let with_key = row(&q, true);
        assert_eq!(with_key.kind, ItemKind::Gif);
        assert_eq!(with_key.title, "gatti");
        assert_eq!(with_key.subtitle, "Cerca GIF su GIPHY");
        let without = row(&q, false);
        assert_eq!(without.action, Action::System(SystemCommand::LumenSettings));
    }
}
