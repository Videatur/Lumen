//! Reads the definitions out of a Wiktionary page's wikitext.
//!
//! Each edition lays its pages out its own way, so each has a small parser
//! (`it.rs`, `en.rs`…) that finds the section of the edition's own language
//! and its parts of speech, numbered senses and examples. They share the
//! [`Cleaner`], which turns wiki markup into plain text, and the
//! [`Builder`], which collects the entries.

mod de;
mod en;
mod es;
mod fr;
mod it;
mod nl;
mod pl;
mod pt;

use std::ops::Range;

use crate::i18n::Lang;

/// What a page says about a word of the edition's language.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub entries: Vec<Entry>,
    /// IPA without slashes or brackets (`ˈkasa`), if the page gives it.
    pub pronunciation: Option<String>,
    /// Where the word comes from, with the cited forms in italics.
    pub etymology: Option<RichText>,
}

/// Text with italic and bold runs (byte ranges into `text`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RichText {
    pub text: String,
    pub italic: Vec<Range<usize>>,
    pub bold: Vec<Range<usize>>,
}

/// One part of speech of a word and its senses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// "sostantivo", "Noun"…, as the edition names it; may be empty.
    pub part_of_speech: String,
    pub senses: Vec<Sense>,
}

/// One meaning of a word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sense {
    pub definition: String,
    /// The first usage example, if the page has one.
    pub example: Option<String>,
}

/// Longest definition, example and etymology kept, in characters.
const MAX_DEFINITION: usize = 400;
const MAX_EXAMPLE: usize = 220;
const MAX_ETYMOLOGY: usize = 420;

/// Whether the Wiktionary in `lang` has a parser here.
pub fn supports(lang: Lang) -> bool {
    matches!(
        lang,
        Lang::It | Lang::En | Lang::De | Lang::Fr | Lang::Es | Lang::Pt | Lang::Nl | Lang::Pl
    )
}

/// What the page `page` of the Wiktionary in `lang` says about the word in
/// that same language. No entries when the page has no such section (or
/// the edition is not supported).
pub fn parse(lang: Lang, wikitext: &str, page: &str) -> Page {
    match lang {
        Lang::It => it::parse(wikitext, page),
        Lang::En => en::parse(wikitext, page),
        Lang::De => de::parse(wikitext, page),
        Lang::Fr => fr::parse(wikitext, page),
        Lang::Es => es::parse(wikitext, page),
        Lang::Pt => pt::parse(wikitext, page),
        Lang::Nl => nl::parse(wikitext, page),
        Lang::Pl => pl::parse(wikitext, page),
        _ => Page::default(),
    }
}

// ---------------------------------------------------------------------------
// Page structure

/// A `== Heading ==` line: its level and its trimmed text.
fn heading(line: &str) -> Option<(usize, &str)> {
    let line = line.trim();
    let open = line.len() - line.trim_start_matches('=').len();
    let close = line.len() - line.trim_end_matches('=').len();
    let level = open.min(close);
    (level > 0 && line.len() > open + close).then(|| (level, line[open..line.len() - close].trim()))
}

/// The lines from the first one where `start` holds (excluded) to the next
/// one where `end` holds (excluded).
fn section(text: &str, start: impl Fn(&str) -> bool, end: impl Fn(&str) -> bool) -> Option<&str> {
    let mut offset = 0;
    let mut begin = None;
    for line in text.split_inclusive('\n') {
        match begin {
            None if start(line) => begin = Some(offset + line.len()),
            Some(begin) if end(line) => return Some(&text[begin..offset]),
            _ => {}
        }
        offset += line.len();
    }
    begin.map(|begin| &text[begin..])
}

/// The lines of `text`, a template that spans several lines joined into
/// one (`{{exemple | lang=fr\n | Il est rare…}}`).
fn logical_lines(text: &str) -> Vec<String> {
    /// A template left open this long is broken: give up joining.
    const MAX_JOINED: usize = 60;
    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0isize;
    let mut joined = 0;
    for line in text.lines() {
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(line);
        let count = |s: &str| isize::try_from(line.matches(s).count()).unwrap_or(isize::MAX);
        depth += count("{{") - count("}}");
        joined += 1;
        if depth <= 0 || joined >= MAX_JOINED {
            out.push(std::mem::take(&mut current));
            depth = 0;
            joined = 0;
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// The lines after the first one where `start` holds, up to the next one
/// where `end` holds.
fn block(lines: &[String], start: impl Fn(&str) -> bool, end: impl Fn(&str) -> bool) -> Vec<&str> {
    lines
        .iter()
        .skip_while(|l| !start(l))
        .skip(1)
        .take_while(|l| !end(l))
        .map(String::as_str)
        .collect()
}

/// Every template written directly in `text` (not inside another one),
/// in order.
fn templates(text: &str) -> Vec<Template<'_>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find("{{") {
        let start = from + i;
        let Some(len) = matching(&text[start..], "{{", "}}") else {
            break;
        };
        out.push(Template::parse(&text[start + 2..start + len - 2]));
        from = start + len;
    }
    out
}

/// `/ˈkasa/` or `[ˈkasa]` → `ˈkasa`; `None` when blank.
fn ipa(text: &str) -> Option<String> {
    let ipa = text
        .trim()
        .trim_matches(['/', '[', ']', ' '])
        .trim()
        .to_owned();
    (!ipa.is_empty() && !ipa.contains(['{', '<', '|'])).then_some(ipa)
}

/// The etymology made of `lines`: list marks dropped, joined, cleaned.
fn etymology(cleaner: &Cleaner<'_>, lines: &[&str]) -> Option<RichText> {
    let joined = lines
        .iter()
        .map(|l| l.trim_start_matches([':', '*', '#', ' ']))
        // Pictures: their captions are not part of the text.
        .filter(|l| !l.starts_with("[["))
        .filter(|l| {
            !l.is_empty() && lone_template(l).is_none_or(|t| !t.args.is_empty() || l.len() > 40)
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut rich = cleaner.rich(&joined);
    // "…to burial." + "." left by a template.
    while rich.text.ends_with("..") && !rich.text.ends_with("...") {
        rich.text.pop();
    }
    let len = rich.text.len();
    for range in rich.italic.iter_mut().chain(rich.bold.iter_mut()) {
        range.end = range.end.min(len);
    }
    (rich.text.chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .then(|| shorten_rich(rich, MAX_ETYMOLOGY))
}

/// `rich` cut like [`shorten`].
fn shorten_rich(rich: RichText, max: usize) -> RichText {
    if rich.text.chars().count() <= max {
        return rich;
    }
    let short = shorten(&rich.text, max);
    let keep = short.trim_end_matches('…').len();
    let clip = |ranges: Vec<Range<usize>>| {
        ranges
            .into_iter()
            .filter(|r| r.start < keep)
            .map(|r| r.start..r.end.min(keep))
            .collect()
    };
    RichText {
        italic: clip(rich.italic),
        bold: clip(rich.bold),
        text: short,
    }
}

/// A `#`, `#*`, `#:`… list line: its marks and the text after them.
fn list_item(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_end();
    if !line.starts_with('#') {
        return None;
    }
    let body = line.trim_start_matches(['#', '*', ':']);
    Some((&line[..line.len() - body.len()], body))
}

/// The only template of a line that holds nothing else (`{{-sost-|it}}`).
fn lone_template(line: &str) -> Option<Template<'_>> {
    let line = line.trim();
    let inner = line.strip_prefix("{{")?.strip_suffix("}}")?;
    (matching(line, "{{", "}}") == Some(line.len())).then(|| Template::parse(inner))
}

// ---------------------------------------------------------------------------
// Collecting the entries

#[derive(Debug, Default)]
struct Builder {
    entries: Vec<Entry>,
    /// The label of each sense of each entry (`1`, `1.1`), for the editions
    /// that list the examples apart (German, Polish).
    labels: Vec<Vec<String>>,
    /// Whether senses are being collected (inside a part of speech).
    open: bool,
}

impl Builder {
    /// Starts an entry for `pos`, or stops collecting senses on `None`
    /// (sections such as etymology or translations).
    fn part_of_speech(&mut self, pos: Option<String>) {
        self.open = pos.is_some();
        if let Some(pos) = pos {
            self.entries.push(Entry {
                part_of_speech: pos,
                senses: Vec::new(),
            });
            self.labels.push(Vec::new());
        }
    }

    fn sense(&mut self, label: Option<&str>, definition: &str) {
        if !self.open || definition.is_empty() {
            return;
        }
        let repeated = self
            .entries
            .last()
            .is_some_and(|e| e.senses.iter().any(|s| s.definition == definition));
        if repeated {
            return;
        }
        if let (Some(entry), Some(labels)) = (self.entries.last_mut(), self.labels.last_mut()) {
            entry.senses.push(Sense {
                definition: shorten(definition, MAX_DEFINITION),
                example: None,
            });
            labels.push(label.unwrap_or_default().to_owned());
        }
    }

    /// The example of the last sense, unless it has one.
    fn example(&mut self, example: &str) {
        if !self.open {
            return;
        }
        if let Some(sense) = self.entries.last_mut().and_then(|e| e.senses.last_mut()) {
            set_example(sense, example);
        }
    }

    /// The example of the sense labelled `label`, in the current entry or
    /// else in an earlier one.
    fn example_for(&mut self, label: &str, example: &str) {
        for (entry, labels) in self.entries.iter_mut().zip(&self.labels).rev() {
            if let Some(i) = labels.iter().position(|l| l == label) {
                set_example(&mut entry.senses[i], example);
                return;
            }
        }
    }

    fn finish(self) -> Vec<Entry> {
        self.entries
            .into_iter()
            .filter(|e| !e.senses.is_empty())
            .collect()
    }
}

fn set_example(sense: &mut Sense, example: &str) {
    let example = example.trim();
    if sense.example.is_none() && example.chars().count() > 1 {
        sense.example = Some(shorten(example, MAX_EXAMPLE));
    }
}

/// `text` cut at a word boundary to at most `max` characters, with `…`.
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let cut: String = text.chars().take(max).collect();
    let cut = cut.rfind(' ').map_or(cut.as_str(), |i| &cut[..i]);
    format!("{}…", cut.trim_end_matches([',', ';', ':', ' ']))
}

// ---------------------------------------------------------------------------
// Wiki markup to plain text

/// A `{{name|arg|key=value}}` call, its parts still raw markup.
#[derive(Debug)]
struct Template<'a> {
    name: &'a str,
    args: Vec<&'a str>,
}

impl<'a> Template<'a> {
    /// `inner` is what is between the braces.
    fn parse(inner: &'a str) -> Self {
        let mut parts = split_top_level(inner, '|').into_iter();
        Self {
            name: parts.next().unwrap_or_default().trim(),
            args: parts.collect(),
        }
    }

    /// The name in lower case (the first letter of a name is not
    /// case-sensitive on `MediaWiki`).
    fn key(&self) -> String {
        self.name.to_lowercase()
    }

    /// The unnamed arguments, trimmed.
    fn positional(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.args
            .iter()
            .filter(|a| named_key(a).is_none())
            .map(|a| a.trim())
    }

    /// The unnamed argument `i`, from 0, if not blank.
    fn pos(&self, i: usize) -> Option<&'a str> {
        self.positional().nth(i).filter(|a| !a.is_empty())
    }

    /// The argument `key=…`, if not blank.
    fn named(&self, key: &str) -> Option<&'a str> {
        self.args.iter().find_map(|a| {
            let (k, v) = a.split_once('=')?;
            (named_key(a).is_some() && k.trim() == key)
                .then(|| v.trim())
                .filter(|v| !v.is_empty())
        })
    }
}

/// The key of a `key=value` argument.
fn named_key(arg: &str) -> Option<&str> {
    let (key, _) = arg.split_once('=')?;
    let key = key.trim();
    (!key.is_empty()
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-')))
    .then_some(key)
}

/// Turns a template of one edition into text; `None` drops it.
type TemplateFn = fn(&Template<'_>, &Cleaner<'_>) -> Option<String>;

/// Turns wiki markup into plain text: links become their text, templates
/// what the edition's [`TemplateFn`] makes of them, the rest (files,
/// references, HTML, bold and italics) disappears.
struct Cleaner<'a> {
    /// The page's title, for the templates that stand for it (`{{Pn}}`).
    page: &'a str,
    templates: TemplateFn,
}

impl<'a> Cleaner<'a> {
    fn new(page: &'a str, templates: TemplateFn) -> Self {
        Self { page, templates }
    }

    fn clean(&self, markup: &str) -> String {
        tidy(&self.expand(&strip_html(markup)))
    }

    /// Like [`Self::clean`], keeping `''italics''` and `'''bold'''`.
    fn rich(&self, markup: &str) -> RichText {
        let marked = spacing(&self.expand(&strip_html(markup)));
        let mut rich = RichText::default();
        let (mut italic, mut bold) = (None::<usize>, None::<usize>);
        let mut rest = marked.as_str();
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix("'''") {
                match bold.take() {
                    Some(start) => rich.bold.push(start..rich.text.len()),
                    None => bold = Some(rich.text.len()),
                }
                rest = after;
            } else if let Some(after) = rest.strip_prefix("''") {
                match italic.take() {
                    Some(start) => rich.italic.push(start..rich.text.len()),
                    None => italic = Some(rich.text.len()),
                }
                rest = after;
            } else {
                let c = rest.chars().next().unwrap_or(' ');
                rich.text.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        let end = rich.text.len();
        rich.italic.extend(italic.map(|start| start..end));
        rich.bold.extend(bold.map(|start| start..end));
        // Spaces left at the edges by the removed quotes.
        let trimmed = rich.text.trim_end().len();
        let lead = rich.text.len() - rich.text.trim_start().len();
        let fix = |ranges: &mut Vec<Range<usize>>| {
            *ranges = ranges
                .iter()
                .map(|r| {
                    r.start.saturating_sub(lead).min(trimmed - lead)
                        ..r.end.min(trimmed).saturating_sub(lead)
                })
                .filter(|r| r.start < r.end)
                .collect();
        };
        if trimmed > lead {
            fix(&mut rich.italic);
            fix(&mut rich.bold);
            rich.text = rich.text[lead..trimmed].to_owned();
        } else {
            rich = RichText::default();
        }
        rich
    }

    /// Argument `i` of `t`, cleaned; `None` when blank.
    fn arg(&self, t: &Template<'_>, i: usize) -> Option<String> {
        t.pos(i).map(|a| self.clean(a)).filter(|a| !a.is_empty())
    }

    /// `(a, b)` from the cleaned unnamed arguments of `t` after the first
    /// `skip`; `None` when there are none.
    fn labels(&self, t: &Template<'_>, skip: usize) -> Option<String> {
        let labels: Vec<String> = t
            .positional()
            .skip(skip)
            .filter(|a| !matches!(*a, "_" | "" | "and" | "or"))
            .map(|a| self.clean(a))
            .filter(|a| !a.is_empty())
            .collect();
        (!labels.is_empty()).then(|| format!("({})", labels.join(", ")))
    }

    fn expand(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(start) = rest.find(['{', '[']) {
            out.push_str(&rest[..start]);
            let tail = &rest[start..];
            if let Some(after) = tail.strip_prefix("{{") {
                let Some(end) = matching(tail, "{{", "}}") else {
                    rest = after;
                    continue;
                };
                let template = Template::parse(&tail[2..end - 2]);
                if let Some(text) = (self.templates)(&template, self) {
                    out.push_str(&text);
                }
                rest = &tail[end..];
            } else if let Some(after) = tail.strip_prefix("[[") {
                let Some(end) = matching(tail, "[[", "]]") else {
                    rest = after;
                    continue;
                };
                out.push_str(&self.link(&tail[2..end - 2]));
                rest = &tail[end..];
            } else if tail.starts_with("[http") || tail.starts_with("[//") {
                let end = tail.find(']').map_or(tail.len(), |i| i + 1);
                let inner = tail[1..end].trim_end_matches(']');
                if let Some((_, label)) = inner.split_once(' ') {
                    out.push_str(&self.expand(label));
                }
                rest = &tail[end..];
            } else {
                out.push_str(&tail[..1]);
                rest = &tail[1..];
            }
        }
        out.push_str(rest);
        out
    }

    /// The text of `[[target|label]]` (inner part); files, categories and
    /// links to other languages show nothing.
    fn link(&self, inner: &str) -> String {
        let mut parts = split_top_level(inner, '|').into_iter();
        let target = self.expand(parts.next().unwrap_or_default());
        let target = target.trim().trim_start_matches(':');
        let label = parts.last();
        if let Some((namespace, page)) = target.split_once(':') {
            let namespace = namespace.trim().to_lowercase();
            if HIDDEN_NAMESPACES.contains(&namespace.as_str()) {
                return String::new();
            }
            let interwiki = ["w", "q", "s", "b", "n", "v", "wikt", "wikipedia"];
            if label.is_none() {
                return if interwiki.contains(&namespace.as_str()) {
                    page.trim().to_owned()
                } else if namespace.len() <= 3 && namespace.chars().all(|c| c.is_ascii_lowercase())
                {
                    // [[en:house]]: the same page in another language.
                    String::new()
                } else {
                    target.to_owned()
                };
            }
        }
        match label {
            Some(label) => self.expand(label),
            None => target.split('#').next().unwrap_or(target).to_owned(),
        }
    }
}

/// Namespaces of files and categories in the editions read here.
const HIDDEN_NAMESPACES: &[&str] = &[
    "file",
    "image",
    "media",
    "immagine",
    "datei",
    "bild",
    "fichier",
    "archivo",
    "imagen",
    "ficheiro",
    "arquivo",
    "imagem",
    "bestand",
    "afbeelding",
    "plik",
    "grafika",
    "category",
    "categoria",
    "kategorie",
    "catégorie",
    "categoría",
    "categorie",
    "kategoria",
];

/// The end (exclusive) of the `open … close` group that `text` starts
/// with, counting nested groups.
fn matching(text: &str, open: &str, close: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if rest.starts_with(open) {
            depth += 1;
            i += open.len();
        } else if rest.starts_with(close) {
            depth = depth.checked_sub(1)?;
            i += close.len();
            if depth == 0 {
                return Some(i);
            }
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    None
}

/// `text` split at `separator`, except inside `{{…}}` and `[[…]]`.
fn split_top_level(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut braces, mut brackets) = (0usize, 0usize);
    let mut start = 0;
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if rest.starts_with("{{") {
            braces += 1;
            i += 2;
        } else if rest.starts_with("}}") {
            braces = braces.saturating_sub(1);
            i += 2;
        } else if rest.starts_with("[[") {
            brackets += 1;
            i += 2;
        } else if rest.starts_with("]]") {
            brackets = brackets.saturating_sub(1);
            i += 2;
        } else {
            let c = rest.chars().next().unwrap_or(' ');
            if c == separator && braces == 0 && brackets == 0 {
                parts.push(&text[start..i]);
                start = i + c.len_utf8();
            }
            i += c.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts
}

/// Splits `text` at the first `separator` outside templates and links.
fn split_once_top_level(text: &str, separator: char) -> Option<(&str, &str)> {
    let parts = split_top_level(text, separator);
    (parts.len() > 1).then(|| {
        let head = parts[0];
        (head, &text[head.len() + separator.len_utf8()..])
    })
}

/// Plain text of an HTML fragment (the definitions of the fallback).
pub(super) fn html_to_text(html: &str) -> String {
    tidy(&strip_html(html))
}

/// Removes comments, references and HTML tags (keeping their content) and
/// decodes the common entities.
fn strip_html(text: &str) -> String {
    let mut text = text.to_owned();
    while let Some(start) = text.find("<!--") {
        let end = text[start..]
            .find("-->")
            .map_or(text.len(), |i| start + i + 3);
        text.replace_range(start..end, "");
    }
    // References, styles and scripts, with their content.
    for name in ["ref", "style", "script"] {
        text = drop_elements(&text, name);
    }
    let out = text;
    // Any other tag; its content stays.
    let mut plain = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(start) = rest.find('<') {
        plain.push_str(&rest[..start]);
        let tail = &rest[start..];
        let is_tag = tail[1..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '/');
        if let (true, Some(end)) = (is_tag, tail.find('>')) {
            let tag = tail[1..end].trim_start_matches('/').to_ascii_lowercase();
            if tag.starts_with("br") || tag.starts_with("li") || tag.starts_with('p') {
                plain.push(' ');
            }
            rest = &tail[end + 1..];
        } else {
            plain.push('<');
            rest = &tail[1..];
        }
    }
    plain.push_str(rest);
    decode_entities(&plain)
}

/// `text` without the `<name …>…</name>` and `<name …/>` elements.
fn drop_elements(text: &str, name: &str) -> String {
    let close_tag = format!("</{name}>");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = find_tag(rest, name) {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let open_end = tail.find('>').map_or(tail.len(), |i| i + 1);
        if tail[..open_end].ends_with("/>") {
            rest = &tail[open_end..];
        } else {
            let close = tail
                .to_ascii_lowercase()
                .find(&close_tag)
                .map_or(tail.len(), |i| i + close_tag.len());
            rest = &tail[close.max(open_end)..];
        }
    }
    out.push_str(rest);
    out
}

/// Where the next `<name` tag (any case) starts in `text`.
fn find_tag(text: &str, name: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find('<') {
        let at = from + i;
        let after = &lower[at + 1..];
        if after.starts_with(name)
            && after[name.len()..]
                .chars()
                .next()
                .is_none_or(|c| c == '>' || c == '/' || c.is_whitespace())
        {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let decoded = tail.find(';').filter(|&end| end <= 10).and_then(|end| {
            let name = &tail[1..end];
            let c = match name {
                "nbsp" | "#160" | "thinsp" | "ensp" | "emsp" => ' ',
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" | "#39" => '\'',
                "ndash" => '–',
                "mdash" => '—',
                "hellip" => '…',
                _ => {
                    let code = name.strip_prefix('#')?;
                    let value = match code.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => code.parse().ok()?,
                    };
                    char::from_u32(value)?
                }
            };
            Some((c, end + 1))
        });
        if let Some((c, len)) = decoded {
            out.push(c);
            rest = &tail[len..];
        } else {
            out.push('&');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Drops bold and italic quotes, joins spaces and fixes the spacing that
/// removed markup leaves behind.
fn tidy(text: &str) -> String {
    spacing(&text.replace("'''", "").replace("''", ""))
}

/// Joins spaces and fixes the spacing that removed markup leaves behind.
fn spacing(text: &str) -> String {
    let mut out = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for (from, to) in [
        (" ,", ","),
        (" .", "."),
        ("( ", "("),
        (" )", ")"),
        ("()", ""),
        ("(, ", "("),
        (" ;", ";"),
        (",,", ","),
        (",.", "."),
        ("  ", " "),
    ] {
        while out.contains(from) {
            out = out.replace(from, to);
        }
    }
    out.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':'))
        .to_owned()
}

/// `text` with its first letter in upper case.
pub(super) fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(t: &Template<'_>, c: &Cleaner<'_>) -> Option<String> {
        match t.key().as_str() {
            "pn" => Some(c.page.to_owned()),
            "term" => c.labels(t, 0),
            _ => None,
        }
    }

    fn clean(markup: &str) -> String {
        Cleaner::new("casa", plain).clean(markup)
    }

    #[test]
    fn links_and_quotes() {
        assert_eq!(
            clean("[[edificio]] [[costruito|costruita]]"),
            "edificio costruita"
        );
        assert_eq!(
            clean("''un mio amico'' '''ha''' una casa"),
            "un mio amico ha una casa"
        );
        assert_eq!(
            clean("[[casa#Latino|casa]] e [[casa#Latino]]"),
            "casa e casa"
        );
        assert_eq!(clean("[[w:Fuß (Einheit)|′]] [[q:Dante]]"), "′ Dante");
        assert_eq!(clean("una [[en:house]]"), "una");
        assert_eq!(
            clean("prima [[File:X.jpg|thumb|una casa [[recintata]]]] dopo"),
            "prima dopo"
        );
        assert_eq!(clean("[https://example.org sito] web"), "sito web");
    }

    #[test]
    fn templates_references_and_html() {
        assert_eq!(
            clean("{{Term|architettura|it}} [[edificio]] {{ignoto|a|b}}"),
            "(architettura, it) edificio"
        );
        assert_eq!(clean("la {{Pn}} nuova"), "la casa nuova");
        assert_eq!(
            clean(
                "gesetzgebende<ref name=\"a\">{{Ref-Duden}}</ref> Körperschaft<ref name=\"b\"/>."
            ),
            "gesetzgebende Körperschaft."
        );
        assert_eq!(
            clean("a<!-- nota -->b &nbsp;c&amp;d <sup>2</sup>"),
            "ab c&d 2"
        );
        assert_eq!(clean("{{nested|{{x|y}}|[[a|b]]}} resto"), "resto");
    }

    #[test]
    fn template_arguments() {
        let t = Template::parse("exemple|Une [[maison]].|lang=fr|source={{w|Balzac}}");
        assert_eq!(t.pos(0), Some("Une [[maison]]."));
        assert_eq!(t.pos(1), None);
        assert_eq!(t.positional().count(), 1, "named arguments are apart");
    }

    #[test]
    fn headings_and_sections() {
        assert_eq!(heading("== {{-it-}} =="), Some((2, "{{-it-}}")));
        assert_eq!(heading("====Noun===="), Some((4, "Noun")));
        assert_eq!(heading("text"), None);
        let text = "a\n==X==\nb\nc\n==Y==\nd\n";
        assert_eq!(
            section(text, |l| l.starts_with("==X"), |l| l.starts_with("==")),
            Some("b\nc\n")
        );
        assert_eq!(section(text, |l| l.starts_with("==Z"), |_| true), None);
        assert_eq!(list_item("#* ''es''"), Some(("#*", " ''es''")));
        assert_eq!(
            logical_lines("a\n#* {{x | y\n | z}}\nb"),
            ["a", "#* {{x | y  | z}}", "b"]
        );
    }

    #[test]
    fn shortens_at_a_word() {
        assert_eq!(shorten("uno due tre", 7), "uno…");
        assert_eq!(shorten("uno", 7), "uno");
    }
}

#[cfg(test)]
mod dump {
    #[test]
    #[ignore = "prints the fixtures"]
    fn dump() {
        use crate::i18n::Lang;
        for (lang, page, text) in [
            (
                Lang::It,
                "casa",
                include_str!("../fixtures/it_casa.wikitext"),
            ),
            (
                Lang::En,
                "house",
                include_str!("../fixtures/en_house.wikitext"),
            ),
            (
                Lang::De,
                "Haus",
                include_str!("../fixtures/de_Haus.wikitext"),
            ),
            (
                Lang::Fr,
                "maison",
                include_str!("../fixtures/fr_maison.wikitext"),
            ),
            (
                Lang::Es,
                "casa",
                include_str!("../fixtures/es_casa.wikitext"),
            ),
            (
                Lang::Pt,
                "casa",
                include_str!("../fixtures/pt_casa.wikitext"),
            ),
            (
                Lang::Nl,
                "huis",
                include_str!("../fixtures/nl_huis.wikitext"),
            ),
            (Lang::Pl, "dom", include_str!("../fixtures/pl_dom.wikitext")),
        ] {
            println!("===== {lang:?} {page}");
            let parsed = super::parse(lang, text, page);
            println!(
                "pron: {:?}\netym: {:?}",
                parsed.pronunciation,
                parsed.etymology.map(|e| e.text)
            );
            for e in parsed.entries {
                println!("-- {}", e.part_of_speech);
                for s in e.senses.iter().take(8) {
                    println!("  * {}\n      ex: {:?}", s.definition, s.example);
                }
            }
        }
    }
}
