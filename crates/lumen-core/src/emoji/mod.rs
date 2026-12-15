//! Emoji search, like the Windows emoji panel (<kbd>Win</kbd>+<kbd>.</kbd>)
//! and Raycast: `emoji cuore` (or `emoji` + <kbd>Tab</kbd> then the words)
//! shows the emoji found in one grid across the window, the same grid as
//! the GIFs; <kbd>Enter</kbd> pastes the selected one where the user was,
//! <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it.
//!
//! Windows has no API to search its own emoji panel, so the data is
//! embedded: the emoji, their groups and skin tones from Unicode
//! (`data/emoji/emoji.txt`, through the `unicode-emoji-json` package) and
//! their names and keywords in the 24 languages from CLDR's annotations
//! (`data/emoji/<lang>.deflate`, Unicode licence). Only the active
//! language and English are decompressed, when the grid opens; the
//! [`Catalog`] is dropped with the grid. The emoji are drawn with the
//! system font (Segoe UI Emoji), so they look as in the Windows panel; the
//! ones the font does not have are left out (see [`Catalog::load`]).

mod text;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub use text::{EmojiText, SECTION, of, text};

use crate::i18n::{self, Lang};
use crate::usage::UsageStore;
use crate::util::strip_word;
use crate::{Action, ItemKind, SearchItem};

/// Words that open the emoji grid, in every language: `emoji cuore`,
/// `emoji` + <kbd>Tab</kbd>.
pub const KEYWORDS: [&str; 2] = ["emoji", "emojis"];

/// Id of the row of `emoji cuore`.
pub const ROW_ID: &str = "emoji:search";

/// Most used emoji shown above the groups while nothing is typed.
pub const FREQUENT: usize = 20;

/// An emoji asked for with a keyword is the top hit, like the GIFs.
const TOP_SCORE: u32 = 10_000;

/// Prefix of the usage ids of the emoji (`emoji:😀`), for
/// [`UsageStore::top`].
const USAGE_PREFIX: &str = "emoji:";

/// The skin-tone modifiers, from light to dark.
const TONES: [char; 5] = [
    '\u{1F3FB}',
    '\u{1F3FC}',
    '\u{1F3FD}',
    '\u{1F3FE}',
    '\u{1F3FF}',
];

const EMOJI: &str = include_str!("../../data/emoji/emoji.txt");

/// The `[emoji]` section of `config.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EmojiConfig {
    /// Emoji keywords are recognized.
    pub enabled: bool,
    /// The skin tone of the people and hands.
    pub skin_tone: SkinTone,
}

impl Default for EmojiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            skin_tone: SkinTone::Default,
        }
    }
}

/// The skin tone of the emoji that have one (👍, 🧑‍💻…).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SkinTone {
    /// As they come: yellow.
    #[default]
    Default,
    Light,
    MediumLight,
    Medium,
    MediumDark,
    Dark,
}

impl SkinTone {
    pub const ALL: [Self; 6] = [
        Self::Default,
        Self::Light,
        Self::MediumLight,
        Self::Medium,
        Self::MediumDark,
        Self::Dark,
    ];

    /// The index of its modifier in [`TONES`], `None` for the default.
    fn modifier(self) -> Option<usize> {
        match self {
            Self::Default => None,
            Self::Light => Some(0),
            Self::MediumLight => Some(1),
            Self::Medium => Some(2),
            Self::MediumDark => Some(3),
            Self::Dark => Some(4),
        }
    }

    /// As shown in the settings: `👋🏽 carnagione olivastra`.
    pub fn label(self) -> String {
        match self.modifier() {
            None => format!("👋 {}", text().tone_default),
            Some(i) => {
                let names = tone_names(i18n::lang());
                let name = names.get(i).map_or("", String::as_str);
                format!("👋{} {name}", TONES[i])
            }
        }
    }
}

/// One emoji, with its name and keywords in the active language.
#[derive(Debug, Clone)]
pub struct Emoji {
    /// The emoji as it comes, without a skin tone: also its id.
    pub glyph: Box<str>,
    /// Its five skin tones, from light to dark, if it has them.
    tones: Option<Box<[Box<str>; 5]>>,
    /// Its group: an index of [`EmojiText::groups`].
    pub group: u8,
    /// "faccina con un gran sorriso"; English when CLDR has no name.
    pub name: Box<str>,
    /// The name, folded (see [`fold`]).
    name_folded: Box<str>,
    /// The keywords, folded, each between tabs: "\tsorriso\tfelice\t".
    keywords: Box<str>,
    /// Every word of the name and keywords, folded, each after a space.
    words: Box<str>,
    /// The same in English, searched too in every language.
    english: Box<str>,
}

impl Emoji {
    /// The emoji in `tone`, when it has skin tones.
    pub fn with_tone(&self, tone: SkinTone) -> &str {
        match (&self.tones, tone.modifier()) {
            (Some(tones), Some(i)) => &tones[i],
            _ => &self.glyph,
        }
    }

    /// Its id for the usage statistics: `emoji:😀`.
    pub fn usage_id(&self) -> String {
        format!("{USAGE_PREFIX}{}", self.glyph)
    }
}

/// The emoji in Unicode's order, with their text in one language.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    emoji: Vec<Emoji>,
    by_glyph: HashMap<Box<str>, usize>,
}

impl Catalog {
    /// Every emoji for which `supported` is true, named in `lang` (and
    /// searchable in English too). `supported` gets the code points that
    /// make a glyph of the font (see [`font_chars`]).
    pub fn load(lang: Lang, supported: impl Fn(&str) -> bool) -> Self {
        let local_text = names(lang);
        let english_text = (lang != Lang::En).then(|| names(Lang::En));
        let local: Vec<&str> = local_text.lines().collect();
        let english: Option<Vec<&str>> = english_text.as_deref().map(|t| t.lines().collect());
        let mut emoji = Vec::new();
        for (i, line) in EMOJI.lines().enumerate() {
            let mut fields = line.split('\t');
            let (Some(glyph), Some(group)) = (fields.next(), fields.next()) else {
                continue;
            };
            let _version = fields.next();
            if !supported(glyph) {
                continue;
            }
            let tones = fields.next().and_then(|tones| {
                let tones: Vec<Box<str>> = tones.split(' ').map(Box::from).collect();
                <Box<[Box<str>; 5]>>::try_from(tones.into_boxed_slice()).ok()
            });
            let english_line = english
                .as_ref()
                .map_or_else(|| local.get(i).copied(), |en| en.get(i).copied())
                .unwrap_or_default();
            let local_line = local
                .get(i)
                .copied()
                .filter(|l| !l.is_empty())
                .unwrap_or(english_line);
            let (name, keywords) = local_line.split_once('\t').unwrap_or((local_line, ""));
            let name_folded = fold(name);
            let keywords: Vec<String> = keywords.split('\t').map(fold).collect();
            let words = words_of(
                std::iter::once(name_folded.as_str()).chain(keywords.iter().map(String::as_str)),
            );
            let english = if english.is_some() {
                words_of(
                    english_line
                        .split('\t')
                        .map(fold)
                        .collect::<Vec<_>>()
                        .iter()
                        .map(String::as_str),
                )
            } else {
                String::new()
            };
            // Unicode's groups, with "people & body" merged into
            // "smileys & emotion", as in the Windows panel.
            let group: u8 = group.parse().unwrap_or(0);
            emoji.push(Emoji {
                glyph: glyph.into(),
                tones,
                group: group.saturating_sub(1),
                name: name.into(),
                name_folded: name_folded.into(),
                keywords: format!("\t{}\t", keywords.join("\t")).into(),
                words: words.into(),
                english: english.into(),
            });
        }
        let by_glyph = emoji
            .iter()
            .enumerate()
            .map(|(i, e)| (e.glyph.clone(), i))
            .collect();
        Self { emoji, by_glyph }
    }

    pub fn len(&self) -> usize {
        self.emoji.len()
    }

    pub fn is_empty(&self) -> bool {
        self.emoji.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Emoji> {
        self.emoji.get(index)
    }

    /// The index of `glyph` (without a skin tone).
    pub fn find(&self, glyph: &str) -> Option<usize> {
        self.by_glyph.get(glyph).copied()
    }

    /// The emoji matching `query`, best first (the name itself, a keyword,
    /// the start of the name, then every word found), in Unicode's order
    /// among equals. Every word typed must start a word of the name or of
    /// the keywords, in the active language or in English.
    pub fn search(&self, query: &str) -> Vec<usize> {
        let query = fold(query.trim());
        let terms: Vec<&str> = query
            .split(|c: char| !is_word_char(c))
            .filter(|t| !t.is_empty())
            .collect();
        if terms.is_empty() {
            return Vec::new();
        }
        let phrase = terms.join(" ");
        let has_all = |words: &str| terms.iter().all(|t| words.contains(&format!(" {t}")));
        let mut found: Vec<(u8, usize)> = self
            .emoji
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let rank = if *e.name_folded == phrase {
                    0
                } else if e.keywords.contains(&format!("\t{phrase}\t")) {
                    1
                } else if e.name_folded.starts_with(&phrase) {
                    2
                } else if has_all(&words_of(std::iter::once(&*e.name_folded))) {
                    3
                } else if has_all(&e.words) {
                    4
                } else if has_all(&e.english) {
                    5
                } else {
                    return None;
                };
                Some((rank, i))
            })
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, i)| i).collect()
    }

    /// The most used emoji, most used first, at most `limit`.
    pub fn frequent(&self, usage: &UsageStore, limit: usize) -> Vec<usize> {
        usage
            .top(USAGE_PREFIX, limit)
            .into_iter()
            .filter_map(|id| self.find(&id[USAGE_PREFIX.len()..]))
            .collect()
    }
}

/// The names of `lang`: one line per emoji of `emoji.txt` (empty when
/// CLDR has none), then the five skin tones. Decompressed when asked
/// (about a millisecond), not kept.
fn names(lang: Lang) -> String {
    miniz_oxide::inflate::decompress_to_vec(compressed(lang))
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default()
}

/// The five skin-tone names of `lang` ("carnagione chiara"…).
fn tone_names(lang: Lang) -> Vec<String> {
    let names = names(lang);
    let lines: Vec<&str> = names.lines().collect();
    lines[lines.len().saturating_sub(5)..]
        .iter()
        .map(|&l| l.to_owned())
        .collect()
}

fn compressed(lang: Lang) -> &'static [u8] {
    macro_rules! data {
        ($code:literal) => {
            include_bytes!(concat!("../../data/emoji/", $code, ".deflate"))
        };
    }
    match lang {
        Lang::Bg => data!("bg"),
        Lang::Cs => data!("cs"),
        Lang::Da => data!("da"),
        Lang::De => data!("de"),
        Lang::El => data!("el"),
        Lang::En => data!("en"),
        Lang::Es => data!("es"),
        Lang::Et => data!("et"),
        Lang::Fi => data!("fi"),
        Lang::Fr => data!("fr"),
        Lang::Ga => data!("ga"),
        Lang::Hr => data!("hr"),
        Lang::Hu => data!("hu"),
        Lang::It => data!("it"),
        Lang::Lt => data!("lt"),
        Lang::Lv => data!("lv"),
        Lang::Mt => data!("mt"),
        Lang::Nl => data!("nl"),
        Lang::Pl => data!("pl"),
        Lang::Pt => data!("pt"),
        Lang::Ro => data!("ro"),
        Lang::Sk => data!("sk"),
        Lang::Sl => data!("sl"),
        Lang::Sv => data!("sv"),
    }
}

/// The characters of `glyph` that the font must have for it to be drawn
/// as one picture: not the joiners and variation selectors, nor the tags
/// of the subdivision flags (🏴󠁧󠁢󠁥󠁮󠁧󠁿) or the ASCII of the keycaps.
pub fn font_chars(glyph: &str) -> impl Iterator<Item = char> + '_ {
    glyph.chars().filter(|c| {
        !c.is_ascii()
            && !matches!(
                c,
                '\u{200D}' | '\u{FE0F}' | '\u{20E3}' | '\u{E0020}'..='\u{E007F}'
            )
    })
}

/// `words` split into words, each after a space: " gran sorriso felice".
fn words_of<'a>(words: impl Iterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for word in words.flat_map(|w| w.split(|c: char| !is_word_char(c))) {
        if !word.is_empty() {
            out.push(' ');
            out.push_str(word);
        }
    }
    out
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '+'
}

/// Lowercase, without the accents of the Latin and Greek letters, so that
/// `citta` finds "città" and `cafe` "café".
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => out.push('a'),
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => out.push('c'),
            'ď' | 'đ' => out.push('d'),
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => out.push('e'),
            'ğ' | 'ģ' => out.push('g'),
            'ì'..='ï' | 'ī' | 'į' | 'ı' => out.push('i'),
            'ķ' => out.push('k'),
            'ĺ' | 'ļ' | 'ľ' | 'ł' => out.push('l'),
            'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => out.push('o'),
            'ŕ' | 'ř' => out.push('r'),
            'ś' | 'ş' | 'š' | 'ș' => out.push('s'),
            'ţ' | 'ť' | 'ț' => out.push('t'),
            'ù'..='ü' | 'ū' | 'ů' | 'ű' | 'ų' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'ß' => out.push_str("ss"),
            'ά' => out.push('α'),
            'έ' => out.push('ε'),
            'ή' => out.push('η'),
            'ί' | 'ϊ' | 'ΐ' => out.push('ι'),
            'ό' => out.push('ο'),
            'ύ' | 'ϋ' | 'ΰ' => out.push('υ'),
            'ώ' => out.push('ω'),
            'ς' => out.push('σ'),
            '’' => out.push('\''),
            c => out.push(c),
        }
    }
    out
}

/// The words of `raw` after an emoji keyword (`emoji cuore`), possibly
/// empty (`emoji`): what follows the emoji tag when <kbd>Tab</kbd> makes
/// one.
pub fn split_keyword(raw: &str) -> Option<String> {
    let text = raw.trim();
    // `emojis` first: `emoji` would not match it as a whole word anyway.
    KEYWORDS
        .iter()
        .rev()
        .find_map(|k| strip_word(text, k))
        .map(|rest| rest.trim().to_owned())
}

/// The words asked for by `raw`: a keyword then words (`emoji cuore`).
/// A keyword alone is not a search: <kbd>Tab</kbd> makes it the tag.
pub fn parse_query(raw: &str) -> Option<String> {
    split_keyword(raw).filter(|rest| !rest.is_empty())
}

/// The row of `emoji cuore`: <kbd>Enter</kbd> opens the grid of `words`.
pub fn row(words: &str) -> SearchItem {
    SearchItem {
        id: ROW_ID.to_owned(),
        title: words.to_owned(),
        subtitle: text().search.to_owned(),
        kind: ItemKind::Emoji,
        // Opened by the launcher, which knows the grid.
        action: Action::CopyToClipboard(String::new()),
        secondary_action: None,
        score: TOP_SCORE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog(lang: Lang) -> Catalog {
        Catalog::load(lang, |_| true)
    }

    fn first(catalog: &Catalog, query: &str) -> String {
        let found = catalog.search(query);
        catalog.get(found[0]).unwrap().glyph.to_string()
    }

    #[test]
    fn every_language_has_every_emoji_and_the_tones() {
        let count = EMOJI.lines().count();
        assert!(count > 1900, "{count}");
        for lang in Lang::ALL {
            assert_eq!(names(lang).lines().count(), count + 5, "{lang:?}");
            assert!(tone_names(lang).iter().all(|n| !n.is_empty()), "{lang:?}");
            let catalog = catalog(lang);
            assert_eq!(catalog.len(), count);
            assert!(catalog.emoji.iter().all(|e| !e.name.is_empty()), "{lang:?}");
        }
    }

    #[test]
    fn searches_names_and_keywords_in_italian_and_english() {
        let it = catalog(Lang::It);
        assert_eq!(first(&it, "cuore rosso"), "❤️");
        assert_eq!(first(&it, "pollice in su"), "👍");
        assert_eq!(first(&it, "PIZZA"), "🍕");
        // Without the accents, and in English.
        assert!(
            it.search("citta")
                .iter()
                .any(|&i| &*it.get(i).unwrap().glyph == "🏙️")
        );
        assert_eq!(first(&it, "thumbs up"), "👍");
        assert!(it.search("zzzqqq").is_empty());
        assert!(it.search("  ").is_empty());
    }

    #[test]
    fn the_name_itself_comes_first() {
        let en = catalog(Lang::En);
        assert_eq!(first(&en, "cat"), "🐈");
        assert_eq!(first(&en, "dog face"), "🐶");
    }

    #[test]
    fn skin_tones_and_groups() {
        let it = catalog(Lang::It);
        let thumbs = it.get(it.find("👍").unwrap()).unwrap();
        assert_eq!(thumbs.with_tone(SkinTone::Default), "👍");
        assert_eq!(thumbs.with_tone(SkinTone::Medium), "👍🏽");
        let heart = it.get(it.find("❤️").unwrap()).unwrap();
        assert_eq!(heart.with_tone(SkinTone::Dark), "❤️");
        // People are with the smileys; flags last.
        assert_eq!(thumbs.group, 0);
        assert_eq!(it.get(it.len() - 1).unwrap().group, 7);
        assert!(SkinTone::Medium.label().starts_with("👋🏽"));
    }

    #[test]
    fn unsupported_emoji_are_left_out() {
        let all = catalog(Lang::En).len();
        let old = Catalog::load(Lang::En, |g| !g.contains('\u{1FAE8}'));
        assert!(old.len() < all);
        assert!(old.find("🫨").is_none());
        let chars: Vec<char> = font_chars("🏴󠁧󠁢󠁥󠁮󠁧󠁿").collect();
        assert_eq!(chars, ['🏴']);
        assert_eq!(font_chars("#️⃣").count(), 0);
    }

    #[test]
    fn keywords() {
        assert_eq!(parse_query("emoji cuore"), Some("cuore".to_owned()));
        assert_eq!(parse_query("Emojis gatto"), Some("gatto".to_owned()));
        assert_eq!(parse_query("emoji"), None);
        assert_eq!(split_keyword("emojis"), Some(String::new()));
        assert_eq!(split_keyword("emojicuore"), None);
        assert_eq!(row("cuore").kind, ItemKind::Emoji);
    }

    #[test]
    fn frequent_follows_the_usage() {
        let it = catalog(Lang::It);
        let mut usage = UsageStore::default();
        usage.record("emoji:🍕");
        usage.record("emoji:👍");
        usage.record("emoji:👍");
        usage.record("app:notepad");
        let frequent: Vec<&str> = it
            .frequent(&usage, 5)
            .into_iter()
            .map(|i| &*it.get(i).unwrap().glyph)
            .collect();
        assert_eq!(frequent, ["👍", "🍕"]);
    }

    #[test]
    fn config_round_trips() {
        let config = EmojiConfig {
            enabled: true,
            skin_tone: SkinTone::MediumDark,
        };
        let text = toml::to_string(&config).unwrap();
        assert!(text.contains("skin_tone = \"medium-dark\""), "{text}");
        assert_eq!(toml::from_str::<EmojiConfig>(&text).unwrap(), config);
    }
}
