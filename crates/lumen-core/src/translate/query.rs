//! Recognizes translation commands in the active language and in English:
//! `traduci in inglese`, `traduci dall'inglese`, `traduci dal francese
//! all'inglese`, `translate to German`, `übersetze ins Englische`,
//! `przetłumacz na angielski`, `käännä englanniksi`, `fordítsd angolra`.
//!
//! A language is named in the active language, in English or in itself
//! (`English`, `deutsch`), or by its ISO code (`en`); its stem is enough
//! (`angielskiego`, `Englische`), so inflected forms count. Text after
//! the command is the text to translate (`traduci in inglese ciao`).

use super::Language;
use super::text::{TranslateText, keyword_texts};
use crate::i18n::{self, Lang};

/// A translation command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// `None`: the service detects it.
    pub source: Option<&'static Language>,
    pub target: &'static Language,
    /// Text typed after the command, to translate.
    pub text: String,
}

impl Command {
    /// The tag: "Rileva lingua → Inglese", "Inglese → Italiano".
    pub fn label(&self) -> String {
        let source = self
            .source
            .map_or_else(|| super::text().auto.to_owned(), Language::display_name);
        format!("{source} → {}", self.target.display_name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir {
    To,
    From,
}

/// A word of the text, lower case, with its byte range in the original.
#[derive(Debug)]
struct Token {
    word: String,
    end: usize,
}

const APOSTROPHES: [char; 3] = ['\'', '’', 'ʼ'];

/// Words split on white space, elisions (`dall'inglese` -> `dall'`,
/// `inglese`) and Maltese articles (`għall-Ingliż` -> `għall-`, `ingliż`).
fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut start = None;
    for (i, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                split_word(text, s, i, &mut tokens);
                start = None;
            }
            _ => {}
        }
    }
    tokens
}

fn split_word(text: &str, start: usize, end: usize, tokens: &mut Vec<Token>) {
    let word = &text[start..end];
    let cut = word
        .char_indices()
        .find(|&(_, c)| APOSTROPHES.contains(&c))
        .map(|(i, c)| i + c.len_utf8())
        .or_else(|| {
            let dash = word.find('-')?;
            (dash <= 6 && word[..dash].ends_with(['l', 'L'])).then_some(dash + 1)
        })
        .filter(|&cut| cut < word.len());
    let push = |tokens: &mut Vec<Token>, from: usize, to: usize| {
        let word = text[from..to].replace(['’', 'ʼ'], "'").to_lowercase();
        tokens.push(Token { word, end: to });
    };
    if let Some(cut) = cut {
        push(tokens, start, start + cut);
        push(tokens, start + cut, end);
    } else {
        push(tokens, start, end);
    }
}

/// The command typed in `raw`, if any.
pub fn parse_command(raw: &str) -> Option<Command> {
    let tokens = tokenize(raw);
    let lang = i18n::lang();
    keyword_texts().find_map(|t| parse_in(t, lang, raw, &tokens))
}

fn parse_in(t: &TranslateText, lang: Lang, raw: &str, tokens: &[Token]) -> Option<Command> {
    let mut at = match_verb(t, tokens)?;
    let mut to = None;
    let mut from = None;
    let mut end = tokens[at - 1].end;
    // At most two languages: `dal francese all'inglese`.
    for phrase in 0..2 {
        let Some((language, dir, next)) = parse_phrase(t, lang, tokens, at) else {
            break;
        };
        // A second language needs a direction word: in `traduci in
        // inglese italia è bella`, "italia" is text.
        let dir = match (dir, phrase) {
            (Some(dir), _) => dir,
            (None, 0) => Dir::To,
            (None, _) => break,
        };
        let slot = match dir {
            Dir::To => &mut to,
            Dir::From => &mut from,
        };
        if slot.is_some() {
            break;
        }
        *slot = Some(language);
        at = next;
        end = tokens[next - 1].end;
    }
    if to.is_none() && from.is_none() {
        return None;
    }
    let own = Language::of_lang(i18n::lang());
    let target = to.unwrap_or_else(|| {
        // `traduci dall'inglese`: into the interface language.
        if from.is_some_and(|f| f.code == own.code) {
            Language::by_code(if own.code == "en" { "it" } else { "en" }).unwrap_or(own)
        } else {
            own
        }
    });
    let source = from.filter(|f| f.code != target.code);
    let text = raw[end..]
        .trim_start()
        .trim_start_matches([':', '-', '–'])
        .trim();
    Some(Command {
        source,
        target,
        text: text.to_owned(),
    })
}

/// The index after the verb that starts `tokens`.
fn match_verb(t: &TranslateText, tokens: &[Token]) -> Option<usize> {
    let first = tokens.first()?;
    t.verbs.contains(&first.word.as_str()).then_some(1)
}

/// A language at `tokens[at..]` with its direction words: the language,
/// its direction if a word or ending gave one, and the next index.
fn parse_phrase(
    t: &TranslateText,
    lang: Lang,
    tokens: &[Token],
    mut at: usize,
) -> Option<(&'static Language, Option<Dir>, usize)> {
    let mut dir = None;
    // Direction words before: `dal`, `ins`, `na`; the first one counts
    // (`uit het Engels`, `para o inglês`).
    while let Some(token) = tokens.get(at) {
        let word = token.word.as_str();
        let found = if t.to.contains(&word) {
            Dir::To
        } else if t.from.contains(&word) {
            Dir::From
        } else if is_neutral(t, word) {
            // `în limba engleză`
            at += 1;
            continue;
        } else {
            break;
        };
        dir.get_or_insert(found);
        at += 1;
    }
    let token = tokens.get(at)?;
    // A bare code only after a direction word: `translate hi there` is
    // not Hindi.
    let (language, ending) = match_language(t, lang, &token.word, dir.is_some())?;
    at += 1;
    if dir.is_none() {
        dir = ending;
    }
    // Words after: `inglise keelde`, `anglų kalbą`.
    while let Some(token) = tokens.get(at) {
        let word = token.word.as_str();
        let (to, from) = (t.post_to.contains(&word), t.post_from.contains(&word));
        if !to && !from {
            break;
        }
        if to != from && dir.is_none() {
            dir = Some(if to { Dir::To } else { Dir::From });
        }
        at += 1;
    }
    Some((language, dir, at))
}

/// A word that goes with a language without a direction (`limba`).
fn is_neutral(t: &TranslateText, word: &str) -> bool {
    t.post_to.contains(&word) && t.post_from.contains(&word)
}

/// The language `word` names, and the direction its ending gives.
fn match_language(
    t: &TranslateText,
    lang: Lang,
    word: &str,
    codes: bool,
) -> Option<(&'static Language, Option<Dir>)> {
    let lenited;
    let mut words = vec![word];
    // Irish lenition: `ó Bhéarla`.
    if lang == Lang::Ga && word.chars().nth(1) == Some('h') {
        let mut chars = word.chars();
        lenited = chars
            .next()
            .into_iter()
            .chain(chars.skip(1))
            .collect::<String>();
        words.push(&lenited);
    }
    let mut best: Option<(usize, &'static Language, usize)> = None;
    let mut tie = false;
    for language in Language::all() {
        let names = [
            language.name_in(lang),
            language.name_in(Lang::En),
            language.native,
        ];
        for word in &words {
            let score = if codes && *word == language.code {
                Some((usize::MAX, word.chars().count()))
            } else {
                names.iter().find_map(|name| stem_score(word, name))
            };
            let Some((score, matched)) = score else {
                continue;
            };
            match best {
                Some((s, l, _)) if s > score || (s == score && std::ptr::eq(l, language)) => {}
                Some((s, _, _)) if s == score => tie = true,
                _ => {
                    best = Some((score, language, matched));
                    tie = false;
                }
            }
        }
    }
    let (score, language, matched) = best?;
    if tie && score != usize::MAX {
        return None;
    }
    let ending: String = word.chars().skip(matched).collect();
    let dir = if ending.is_empty() {
        None
    } else if t.suffix_to.iter().any(|s| ending.ends_with(s)) {
        Some(Dir::To)
    } else if t.suffix_from.iter().any(|s| ending.ends_with(s)) {
        Some(Dir::From)
    } else {
        None
    };
    Some((language, dir))
}

/// How well `word` matches `name` (lower case): the shared prefix in
/// characters (all of it for an exact match), if it is long enough to be
/// the name's stem, and how many characters of `word` it covers.
fn stem_score(word: &str, name: &str) -> Option<(usize, usize)> {
    let name = name.to_lowercase();
    if word == name {
        return Some((usize::MAX - 1, word.chars().count()));
    }
    let name_len = name.chars().count();
    let common = word
        .chars()
        .zip(name.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let needed = name_len.saturating_sub(3).max(4).min(name_len);
    (common >= needed && word.chars().count() >= needed).then_some((common, common))
}
