//! Quicklinks, like Raycast's: a keyword opens a web address in the
//! default browser, and the text typed after it goes into the address
//! (`google gatti neri` searches Google; `google` + <kbd>Tab</kbd> turns
//! the keyword into a tag, then whatever is typed is searched there).
//!
//! A few common sites are built in (each can be switched off); the user
//! adds their own in the settings, stored in `config.toml`:
//!
//! ```toml
//! [quicklinks]
//! enabled = true
//! disabled = ["bing"]            # built-in quicklinks switched off
//!
//! [[quicklinks.links]]
//! name = "Treccani"
//! keyword = "treccani"
//! url = "https://www.treccani.it/enciclopedia/ricerca/{query}/"
//! ```
//!
//! `{query}` is replaced by the typed text, percent-encoded; `{lang}` by
//! the interface language (`it`). A link without `{query}` opens as it
//! is. Only `https://` and `http://` addresses are accepted: the executor
//! refuses anything else.

mod text;

pub use text::{QuicklinksText, of, text};

use serde::{Deserialize, Serialize};

use crate::i18n::{self, Lang};

/// Where the typed text goes in an address.
pub const QUERY: &str = "{query}";
/// Where the interface language goes in an address (`it`, `de`).
pub const LANG: &str = "{lang}";
/// Prefix of the ids of the rows that list a quicklink.
pub const ROW_ID: &str = "quicklink:";
/// Prefix of the ids of the rows that search with a quicklink.
pub const SEARCH_ID: &str = "quicklink-search:";

/// The `[quicklinks]` table of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct QuicklinksConfig {
    /// Quicklinks in the results and as tags.
    pub enabled: bool,
    /// Built-in quicklinks switched off, by id (`"bing"`).
    pub disabled: Vec<String>,
    /// The user's own quicklinks, before the built-in ones: one with the
    /// keyword of a built-in quicklink replaces it.
    pub links: Vec<Quicklink>,
}

impl Default for QuicklinksConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            disabled: Vec::new(),
            links: Vec::new(),
        }
    }
}

/// A quicklink of the user, as stored in `config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Quicklink {
    /// Shown in the results ("Treccani").
    pub name: String,
    /// Typed to use it, one word ("treccani").
    pub keyword: String,
    /// `https://` address, with [`QUERY`] where the typed text goes.
    pub url: String,
}

/// A built-in quicklink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Builtin {
    /// Stable id, used in `quicklinks.disabled`.
    pub id: &'static str,
    pub name: &'static str,
    /// English keywords; the first is the main one.
    keywords: &'static [&'static str],
    /// The address, with [`QUERY`], [`LANG`] and `{amazon}` (the domain of
    /// the language's Amazon store).
    url: &'static str,
    /// Opened by <kbd>Enter</kbd> without text, when not the address' site.
    home: Option<&'static str>,
}

impl Builtin {
    /// Every built-in quicklink, in the order of the settings.
    pub const ALL: [Self; 15] = [
        Self::new(
            "google",
            "Google",
            &["google", "g"],
            "https://www.google.com/search?q={query}",
        ),
        Self::new(
            "youtube",
            "YouTube",
            &["youtube", "yt"],
            "https://www.youtube.com/results?search_query={query}",
        ),
        Self::new(
            "wikipedia",
            "Wikipedia",
            &["wikipedia", "wp"],
            "https://{lang}.wikipedia.org/w/index.php?search={query}",
        ),
        Self {
            home: Some("https://www.google.com/maps"),
            ..Self::new(
                "maps",
                "Google Maps",
                &["maps", "gmaps"],
                "https://www.google.com/maps/search/{query}",
            )
        },
        Self::new(
            "translate",
            "Google Translate",
            &["gtranslate", "gt"],
            "https://translate.google.com/?sl=auto&tl={lang}&text={query}&op=translate",
        ),
        Self::new(
            "images",
            "Google Images",
            &["gimages", "gi"],
            "https://www.google.com/search?tbm=isch&q={query}",
        ),
        Self::new(
            "amazon",
            "Amazon",
            &["amazon"],
            "https://www.amazon.{amazon}/s?k={query}",
        ),
        Self::new(
            "github",
            "GitHub",
            &["github", "gh"],
            "https://github.com/search?q={query}&type=repositories",
        ),
        Self::new(
            "stackoverflow",
            "Stack Overflow",
            &["stackoverflow"],
            "https://stackoverflow.com/search?q={query}",
        ),
        Self::new(
            "duckduckgo",
            "DuckDuckGo",
            &["duckduckgo", "ddg"],
            "https://duckduckgo.com/?q={query}",
        ),
        Self::new(
            "bing",
            "Bing",
            &["bing"],
            "https://www.bing.com/search?q={query}",
        ),
        Self::new(
            "reddit",
            "Reddit",
            &["reddit"],
            "https://www.reddit.com/search/?q={query}",
        ),
        Self::new(
            "imdb",
            "IMDb",
            &["imdb"],
            "https://www.imdb.com/find/?q={query}",
        ),
        Self::new(
            "chatgpt",
            "ChatGPT",
            &["chatgpt", "gpt"],
            "https://chatgpt.com/?q={query}",
        ),
        Self::new(
            "claude",
            "Claude",
            &["claude"],
            "https://claude.ai/new?q={query}",
        ),
    ];

    const fn new(
        id: &'static str,
        name: &'static str,
        keywords: &'static [&'static str],
        url: &'static str,
    ) -> Self {
        Self {
            id,
            name,
            keywords,
            url,
            home: None,
        }
    }

    /// The name in the active language (only Google's services have one).
    pub fn display_name(self) -> String {
        self.label().to_owned()
    }

    /// [`Self::display_name`], borrowed.
    pub fn label(self) -> &'static str {
        let t = text();
        match self.id {
            "translate" => t.translate_name,
            "images" => t.images_name,
            _ => self.name,
        }
    }

    /// The keywords: the English ones, then those of the interface language.
    pub fn keywords(self) -> Vec<String> {
        self.keywords_in(i18n::lang())
    }

    /// The keywords: the English ones, then those of `lang`.
    pub fn keywords_in(self, lang: Lang) -> Vec<String> {
        let mut words: Vec<String> = self.keywords.iter().map(|k| (*k).to_owned()).collect();
        let local: &[&str] = match self.id {
            "maps" => of(lang).maps_keywords,
            _ => &[],
        };
        for word in local {
            let word = word.to_lowercase();
            if !words.contains(&word) {
                words.push(word);
            }
        }
        words
    }

    /// The quicklink, with its address for the active language.
    pub fn link(self) -> Link {
        let lang = i18n::lang();
        let url = self
            .url
            .replace(LANG, translate_code(lang))
            .replace("{amazon}", amazon_domain(lang));
        let home = self.home.map_or_else(|| site_of(&url), str::to_owned);
        Link {
            id: self.id.to_owned(),
            name: self.display_name(),
            keywords: self.keywords(),
            url,
            home,
            builtin: true,
        }
    }
}

/// A quicklink ready to be used: built in or the user's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The built-in id, or `user:` and the position in `quicklinks.links`.
    pub id: String,
    pub name: String,
    /// Lower case; the first is the main one.
    pub keywords: Vec<String>,
    /// The address, with [`QUERY`] if it takes text.
    pub url: String,
    /// Opened by <kbd>Enter</kbd> on a link that takes text, without text.
    pub home: String,
    pub builtin: bool,
}

impl Link {
    fn user(index: usize, link: &Quicklink) -> Self {
        let url = link.url.trim().replace(LANG, i18n::lang().code());
        Self {
            id: format!("user:{index}"),
            name: link.name.trim().to_owned(),
            keywords: vec![link.keyword.trim().to_lowercase()],
            home: site_of(&url),
            url,
            builtin: false,
        }
    }

    /// The main keyword.
    pub fn keyword(&self) -> &str {
        self.keywords.first().map_or("", String::as_str)
    }

    /// Whether the typed text goes into the address (a search), or it
    /// opens as it is.
    pub fn takes_query(&self) -> bool {
        self.url.contains(QUERY)
    }

    /// The address to open for `query`: the search when there is text,
    /// otherwise the site.
    pub fn url_for(&self, query: &str) -> String {
        let query = query.trim();
        if !self.takes_query() {
            return self.url.clone();
        }
        if query.is_empty() {
            return self.home.clone();
        }
        self.url.replace(QUERY, &encode(query))
    }

    fn has_keyword(&self, word: &str) -> bool {
        self.keywords.iter().any(|k| k.as_str() == word)
    }
}

/// The quicklinks in use, built from the configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Quicklinks {
    links: Vec<Link>,
}

impl Quicklinks {
    /// The user's quicklinks, then the built-in ones switched on whose
    /// keywords the user's do not take; none when switched off.
    pub fn new(config: &QuicklinksConfig) -> Self {
        if !config.enabled {
            return Self::default();
        }
        let mut links: Vec<Link> = config
            .links
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.keyword.trim().is_empty() && is_web_url(&l.url))
            .map(|(i, l)| Link::user(i, l))
            .collect();
        for builtin in Builtin::ALL {
            if config.disabled.iter().any(|d| d == builtin.id) {
                continue;
            }
            let mut link = builtin.link();
            link.keywords
                .retain(|k| !links.iter().any(|other| other.has_keyword(k)));
            if !link.keywords.is_empty() {
                links.push(link);
            }
        }
        Self { links }
    }

    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Link> {
        self.links.iter()
    }

    /// The quicklink of a result row (see [`ROW_ID`], [`SEARCH_ID`]).
    pub fn by_row_id(&self, id: &str) -> Option<&Link> {
        let id = id
            .strip_prefix(ROW_ID)
            .or_else(|| id.strip_prefix(SEARCH_ID))?;
        self.links.iter().find(|l| l.id == id)
    }

    /// The quicklink whose keyword is `word` (any case).
    pub fn by_keyword(&self, word: &str) -> Option<&Link> {
        let word = word.trim().to_lowercase();
        self.links.iter().find(|l| l.has_keyword(&word))
    }

    /// `google gatti neri`: the quicklink of the first word and the rest
    /// (empty for the keyword alone).
    pub fn split<'a>(&self, text: &'a str) -> Option<(&Link, &'a str)> {
        let text = text.trim_start();
        let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let link = self.by_keyword(word)?;
        Some((link, rest.trim()))
    }
}

/// Why a quicklink typed in the settings was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invalid {
    NoName,
    /// Empty, or more than one word.
    Keyword,
    /// The keyword of another quicklink (its name).
    KeywordTaken(String),
    /// Not an `https://` or `http://` address.
    Url,
}

impl Invalid {
    /// The message shown in the form, in the active language.
    pub fn message(&self) -> String {
        let t = text();
        match self {
            Self::NoName => t.invalid_name.to_owned(),
            Self::Keyword => t.invalid_keyword.to_owned(),
            Self::KeywordTaken(name) => i18n::fill(t.keyword_taken, name),
            Self::Url => t.invalid_url.to_owned(),
        }
    }

    /// The field the error is about: 0 name, 1 keyword, 2 address.
    pub const fn field(&self) -> usize {
        match self {
            Self::NoName => 0,
            Self::Keyword | Self::KeywordTaken(_) => 1,
            Self::Url => 2,
        }
    }
}

/// Checks a quicklink typed in the settings and tidies it: `editing` is
/// the position of the user's quicklink being changed, if any. A keyword
/// of a built-in quicklink is allowed: the user's replaces it.
pub fn validate(
    config: &QuicklinksConfig,
    editing: Option<usize>,
    name: &str,
    keyword: &str,
    url: &str,
) -> Result<Quicklink, Invalid> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Invalid::NoName);
    }
    let keyword = keyword.trim().to_lowercase();
    if keyword.is_empty() || keyword.contains(char::is_whitespace) {
        return Err(Invalid::Keyword);
    }
    if let Some(other) = config
        .links
        .iter()
        .enumerate()
        .find(|&(i, l)| Some(i) != editing && l.keyword.trim().eq_ignore_ascii_case(&keyword))
    {
        return Err(Invalid::KeywordTaken(other.1.name.clone()));
    }
    let mut url = url.trim().to_owned();
    if !url.contains("://") && !url.is_empty() {
        url.insert_str(0, "https://");
    }
    // `%s`, as in the browsers' search engines, means the same.
    let url = url.replace("%s", QUERY);
    if !is_web_url(&url) {
        return Err(Invalid::Url);
    }
    Ok(Quicklink {
        name: name.to_owned(),
        keyword,
        url,
    })
}

/// An `https://` or `http://` address with a host.
fn is_web_url(url: &str) -> bool {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        // No `user@` (`https://google.com@evil.com` opens evil.com) and no
        // typed text choosing the site.
        !host.is_empty()
            && !host.contains(char::is_whitespace)
            && !host.contains(['@', '\\'])
            && !host.contains(QUERY)
            && !url.contains(['\r', '\n', '"'])
    })
}

/// `https://host/` of an address.
fn site_of(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    format!("{scheme}://{host}/")
}

/// Percent-encodes `text` for any part of an address: everything but
/// letters, digits and `-_.~` (a space is `%20`).
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0F)]));
        }
    }
    out
}

/// The language code Wikipedia and Google Translate use.
const fn translate_code(lang: Lang) -> &'static str {
    lang.code()
}

/// The domain of the Amazon store closest to the language.
const fn amazon_domain(lang: Lang) -> &'static str {
    match lang {
        Lang::It => "it",
        Lang::De => "de",
        Lang::Fr => "fr",
        Lang::Es => "es",
        Lang::Nl => "nl",
        Lang::Pl => "pl",
        Lang::Sv => "se",
        Lang::Ga => "co.uk",
        _ => "com",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::scoped;

    fn user(name: &str, keyword: &str, url: &str) -> Quicklink {
        Quicklink {
            name: name.into(),
            keyword: keyword.into(),
            url: url.into(),
        }
    }

    #[test]
    fn encodes_the_query() {
        assert_eq!(encode("gatti neri"), "gatti%20neri");
        assert_eq!(encode("c++ & più"), "c%2B%2B%20%26%20pi%C3%B9");
        assert_eq!(encode("a-b_c.d~e"), "a-b_c.d~e");
    }

    #[test]
    fn built_in_search() {
        let _it = scoped(Lang::It);
        let links = Quicklinks::new(&QuicklinksConfig::default());
        let (google, rest) = links.split("Google gatti neri").unwrap();
        assert_eq!(google.name, "Google");
        assert_eq!(rest, "gatti neri");
        assert_eq!(
            google.url_for(rest),
            "https://www.google.com/search?q=gatti%20neri"
        );
        assert_eq!(google.url_for(""), "https://www.google.com/");
        let (wiki, _) = links.split("wp").unwrap();
        assert_eq!(
            wiki.url_for("Dante"),
            "https://it.wikipedia.org/w/index.php?search=Dante"
        );
        assert_eq!(links.by_keyword("mappe").unwrap().id, "maps");
        assert_eq!(links.by_keyword("gt").unwrap().name, "Google Traduttore");
        assert!(
            links
                .by_keyword("amazon")
                .unwrap()
                .url
                .contains("amazon.it")
        );
        assert_eq!(
            links.by_keyword("maps").unwrap().url_for(""),
            "https://www.google.com/maps"
        );
        assert!(links.split("gatti").is_none());
    }

    #[test]
    fn user_links_replace_built_in_keywords() {
        let _en = scoped(Lang::En);
        let config = QuicklinksConfig {
            disabled: vec!["bing".into()],
            links: vec![
                user(
                    "Startpage",
                    "g",
                    "https://www.startpage.com/do/search?q={query}",
                ),
                user("Blog", "blog", "https://example.com/blog"),
            ],
            ..QuicklinksConfig::default()
        };
        let links = Quicklinks::new(&config);
        assert_eq!(links.by_keyword("g").unwrap().name, "Startpage");
        assert_eq!(links.by_keyword("google").unwrap().name, "Google");
        assert!(links.by_keyword("bing").is_none());
        let blog = links.by_keyword("BLOG").unwrap();
        assert!(!blog.takes_query());
        assert_eq!(blog.url_for("ignored"), "https://example.com/blog");
        assert_eq!(links.by_row_id("quicklink:user:1"), Some(blog));
        assert!(
            Quicklinks::new(&QuicklinksConfig {
                enabled: false,
                ..config
            })
            .is_empty()
        );
    }

    #[test]
    fn only_web_addresses() {
        let config = QuicklinksConfig {
            links: vec![
                user("Bad", "bad", "file:///C:/Windows/System32/cmd.exe"),
                user("Bad2", "bad2", "javascript:alert(1)"),
            ],
            ..QuicklinksConfig::default()
        };
        let links = Quicklinks::new(&config);
        assert!(links.by_keyword("bad").is_none());
        assert!(links.by_keyword("bad2").is_none());
    }

    #[test]
    fn validation() {
        let _en = scoped(Lang::En);
        let config = QuicklinksConfig {
            links: vec![user("Blog", "blog", "https://example.com")],
            ..QuicklinksConfig::default()
        };
        let ok = validate(
            &config,
            None,
            " Treccani ",
            "Trec",
            "treccani.it/cerca?q=%s",
        )
        .unwrap();
        assert_eq!(
            ok,
            user("Treccani", "trec", "https://treccani.it/cerca?q={query}")
        );
        assert_eq!(
            validate(&config, None, " ", "x", "https://a.b"),
            Err(Invalid::NoName)
        );
        assert_eq!(
            validate(&config, None, "X", "a b", "https://a.b"),
            Err(Invalid::Keyword)
        );
        assert_eq!(
            validate(&config, None, "X", "Blog", "https://a.b"),
            Err(Invalid::KeywordTaken("Blog".into()))
        );
        assert!(validate(&config, Some(0), "Blog", "blog", "https://a.b").is_ok());
        assert_eq!(
            validate(&config, None, "X", "x", "ftp://a.b"),
            Err(Invalid::Url)
        );
        assert_eq!(validate(&config, None, "X", "x", ""), Err(Invalid::Url));
        for deceptive in [
            "https://google.com@evil.com/?q=%s",
            "https://{query}.example.com/",
            "%s.example.com",
            "https://a.b/?q=%s\" --flag",
            r"https://a.b\@evil.com/",
        ] {
            assert_eq!(
                validate(&config, None, "X", "x", deceptive),
                Err(Invalid::Url),
                "{deceptive}"
            );
        }
        assert!(
            validate(
                &config,
                None,
                "X",
                "x",
                "https://{lang}.wikipedia.org/?q=%s"
            )
            .is_ok()
        );
        assert!(
            validate(
                &config,
                None,
                "Google",
                "google",
                "https://www.google.it/search?q={query}"
            )
            .is_ok()
        );
    }

    #[test]
    fn every_language_has_its_text() {
        for lang in Lang::ALL {
            let t = of(lang);
            assert!(t.search_for.matches("{}").count() == 2, "{lang:?}");
            assert!(t.search_on.contains("{}"), "{lang:?}");
            assert!(t.tab_hint.contains("{}"), "{lang:?}");
            assert!(t.placeholder.contains("{}"), "{lang:?}");
            assert!(t.keyword_taken.contains("{}"), "{lang:?}");
        }
    }
}
