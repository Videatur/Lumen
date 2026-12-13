//! The Markdown of a note, recognised line by line for the editor's live
//! formatting: what kind of block each line is (heading, list item,
//! quote, code...) and which bytes of it are bold, italic, struck out,
//! code or links, and which are syntax (`**`, `` ` ``, `[`, `](url)`)
//! that the editor can hide.
//!
//! It is a forgiving subset of `CommonMark`, made for speed (every line is
//! styled at every paint) and for text being typed: an unclosed `**`
//! simply stays plain.

use std::ops::Range;

/// What a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Paragraph,
    /// `#` to `######` (levels above 3 look like 3).
    Heading(u8),
    /// `- `, `* `, `+ `.
    Bullet,
    /// `1. ` or `1) `, with its number.
    Ordered(u32),
    /// `- [ ] ` or `- [x] `.
    Task {
        checked: bool,
    },
    /// `> `.
    Quote,
    /// A line of three backticks or tildes, opening or closing a code block.
    Fence,
    /// A line inside a code block.
    Code,
    /// `---`, `***` or `___`.
    Rule,
}

impl Block {
    /// A list item, which Enter continues.
    pub const fn is_list(self) -> bool {
        matches!(self, Self::Bullet | Self::Ordered(_) | Self::Task { .. })
    }
}

/// A line, recognised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub block: Block,
    /// Leading spaces.
    pub indent: usize,
    /// The block's syntax after the indentation (`## `, `- [ ] `, `> `,
    /// `1. `), byte range in the line; empty for paragraphs and code.
    pub marker: Range<usize>,
}

impl Line {
    /// Where the text after the marker starts.
    pub fn content_start(&self) -> usize {
        if self.marker.is_empty() {
            self.indent
        } else {
            self.marker.end
        }
    }
}

/// Recognises every line of `text` (split at `\n`), following code fences.
pub fn lines(text: &str) -> Vec<Line> {
    let mut in_code = false;
    text.split('\n')
        .map(|line| {
            let line = recognise(line, in_code);
            if line.block == Block::Fence {
                in_code = !in_code;
            }
            line
        })
        .collect()
}

/// Recognises one line; `in_code` when it is inside a code block.
pub fn recognise(line: &str, in_code: bool) -> Line {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let rest = &line[indent..];
    let at = |len: usize| indent..indent + len;
    let plain = |block| Line {
        block,
        indent,
        marker: indent..indent,
    };
    let trimmed = rest.trim_end();
    if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
        return Line {
            block: Block::Fence,
            indent,
            marker: at(rest.len()),
        };
    }
    if in_code {
        return Line {
            block: Block::Code,
            indent: 0,
            marker: 0..0,
        };
    }
    if trimmed.len() >= 3
        && ["-", "*", "_"]
            .iter()
            .any(|c| trimmed.chars().all(|x| x.to_string() == *c))
    {
        return Line {
            block: Block::Rule,
            indent,
            marker: at(rest.len()),
        };
    }
    let hashes = rest.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
        return Line {
            block: Block::Heading(u8::try_from(hashes.min(3)).unwrap_or(3)),
            indent,
            marker: at(hashes + 1),
        };
    }
    for bullet in ["- ", "* ", "+ "] {
        if let Some(after) = rest.strip_prefix(bullet) {
            for (task, checked) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
                if after.starts_with(task) || after == task.trim_end() {
                    let len = (bullet.len() + task.len()).min(rest.len());
                    return Line {
                        block: Block::Task { checked },
                        indent,
                        marker: at(len),
                    };
                }
            }
            return Line {
                block: Block::Bullet,
                indent,
                marker: at(bullet.len()),
            };
        }
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits)
        && (rest[digits..].starts_with(". ") || rest[digits..].starts_with(") "))
        && let Ok(number) = rest[..digits].parse()
    {
        return Line {
            block: Block::Ordered(number),
            indent,
            marker: at(digits + 2),
        };
    }
    if rest.starts_with('>') {
        let len = if rest.starts_with("> ") { 2 } else { 1 };
        return Line {
            block: Block::Quote,
            indent,
            marker: at(len),
        };
    }
    plain(Block::Paragraph)
}

/// Inline styles, one bit each.
pub mod style {
    /// `**bold**`.
    pub const BOLD: u8 = 1;
    /// `*italic*`.
    pub const ITALIC: u8 = 2;
    /// `~~strikethrough~~`.
    pub const STRIKE: u8 = 4;
    /// `` `inline code` ``.
    pub const CODE: u8 = 8;
    /// The text of a `[link](url)`.
    pub const LINK: u8 = 16;
    /// Syntax: `**`, `` ` ``, `[`, `](url)`...
    pub const MARKER: u8 = 32;
}

/// The inline styles of a line's text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inline {
    /// One set of [`style`] bits per byte.
    pub styles: Vec<u8>,
    /// Links: the range of their text, and where they go.
    pub links: Vec<(Range<usize>, String)>,
}

impl Inline {
    /// Ranges of equal style, covering the whole text.
    pub fn runs(&self) -> Vec<(Range<usize>, u8)> {
        let mut runs: Vec<(Range<usize>, u8)> = Vec::new();
        for (i, &s) in self.styles.iter().enumerate() {
            match runs.last_mut() {
                Some((range, style)) if *style == s => range.end = i + 1,
                _ => runs.push((i..i + 1, s)),
            }
        }
        runs
    }

    /// The syntax ranges, which the editor hides away from the cursor.
    pub fn markers(&self) -> Vec<Range<usize>> {
        self.runs()
            .into_iter()
            .filter(|(_, s)| s & style::MARKER != 0)
            .map(|(r, _)| r)
            .collect()
    }

    /// The link at byte `index`, if any.
    pub fn link_at(&self, index: usize) -> Option<&str> {
        self.links
            .iter()
            .find(|(r, _)| r.contains(&index))
            .map(|(_, url)| url.as_str())
    }
}

/// Styles `text` from byte `from` on (the part after the block marker).
pub fn inline(text: &str, from: usize) -> Inline {
    let bytes = text.as_bytes();
    let mut styles = vec![0u8; bytes.len()];
    let mut links = Vec::new();
    let from = from.min(bytes.len());
    // Bytes taken by code spans and link syntax: no emphasis inside.
    let mut taken = vec![false; bytes.len()];
    for b in &mut taken[..from] {
        *b = true;
    }

    // Code spans.
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] == b'`'
            && let Some(close) = find_byte(bytes, b'`', i + 1)
            && close > i + 1
        {
            mark(&mut styles, i..i + 1, style::MARKER);
            mark(&mut styles, close..close + 1, style::MARKER);
            mark(&mut styles, i + 1..close, style::CODE);
            for b in &mut taken[i..=close] {
                *b = true;
            }
            i = close + 1;
            continue;
        }
        i += 1;
    }

    // Links: [text](url).
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] == b'['
            && !taken[i]
            && let Some(close) = find_byte(bytes, b']', i + 1)
            && bytes.get(close + 1) == Some(&b'(')
            && let Some(end) = find_byte(bytes, b')', close + 2)
            && close > i + 1
            && !taken[i..=end].iter().any(|t| *t)
        {
            let url = text[close + 2..end].trim().to_owned();
            mark(&mut styles, i..i + 1, style::MARKER);
            mark(&mut styles, close..end + 1, style::MARKER);
            mark(&mut styles, i + 1..close, style::LINK);
            taken[i] = true;
            for b in &mut taken[close..=end] {
                *b = true;
            }
            links.push((i + 1..close, url));
            i = end + 1;
            continue;
        }
        i += 1;
    }

    // Emphasis: the double markers first, then the single ones.
    for (delimiter, bits) in [
        ("**", style::BOLD),
        ("__", style::BOLD),
        ("~~", style::STRIKE),
        ("*", style::ITALIC),
        ("_", style::ITALIC),
    ] {
        emphasis(text, from, delimiter, bits, &mut styles, &mut taken);
    }
    Inline { styles, links }
}

fn find_byte(bytes: &[u8], byte: u8, from: usize) -> Option<usize> {
    bytes
        .get(from..)?
        .iter()
        .position(|b| *b == byte)
        .map(|p| p + from)
}

fn mark(styles: &mut [u8], range: Range<usize>, bits: u8) {
    for s in &mut styles[range] {
        *s |= bits;
    }
}

/// Pairs of `delimiter` around text that does not start or end with a
/// space: `**bold**`, not `** no **`. `_` only at word edges (`snake_case`
/// stays plain).
fn emphasis(
    text: &str,
    from: usize,
    delimiter: &str,
    bits: u8,
    styles: &mut [u8],
    taken: &mut [bool],
) {
    let bytes = text.as_bytes();
    let len = delimiter.len();
    let word_edges = delimiter.starts_with('_');
    let is_word = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_alphanumeric);
    let at = |taken: &[bool], i: usize| {
        i + len <= bytes.len()
            && &bytes[i..i + len] == delimiter.as_bytes()
            && !taken[i..i + len].iter().any(|t| *t)
    };
    let mut i = from;
    while i + len <= bytes.len() {
        let opens = at(taken, i)
            && bytes.get(i + len).is_some_and(|b| !b.is_ascii_whitespace())
            && !(word_edges && i > 0 && is_word(i - 1));
        if !opens {
            i += 1;
            continue;
        }
        let mut j = i + len + 1;
        let mut close = None;
        while j + len <= bytes.len() {
            if at(taken, j)
                && !bytes[j - 1].is_ascii_whitespace()
                && !(word_edges && is_word(j + len))
                // `**` is not two `*`.
                && !(len == 1
                    && ((bytes.get(j + 1) == Some(&bytes[j]) && !taken[j + 1])
                        || (bytes[j - 1] == bytes[j] && !taken[j - 1])))
                // `***`: the closing `**` is the last two.
                && !(len == 2 && bytes.get(j + 2) == Some(&bytes[j]))
            {
                close = Some(j);
                break;
            }
            j += 1;
        }
        let Some(j) = close else {
            i += 1;
            continue;
        };
        if len == 1 && bytes.get(i + 1) == Some(&bytes[i]) && !taken[i + 1] {
            i += 1;
            continue;
        }
        mark(styles, i..i + len, style::MARKER);
        mark(styles, j..j + len, style::MARKER);
        mark(styles, i + len..j, bits);
        for t in &mut taken[i..i + len] {
            *t = true;
        }
        for t in &mut taken[j..j + len] {
            *t = true;
        }
        i = j + len;
    }
}

/// The marker that continues `line` on a new line (`- `, `- [ ] `, the
/// next number), with its indentation; `None` for lines that are not
/// list items or quotes.
pub fn continuation(text: &str, line: &Line) -> Option<String> {
    let indent = " ".repeat(line.indent);
    let marker = &text[line.marker.clone()];
    Some(match line.block {
        Block::Bullet => format!("{indent}{marker}"),
        Block::Task { .. } => format!("{indent}{}[ ] ", &marker[..2]),
        Block::Ordered(n) => {
            let separator = if marker.contains(')') { ")" } else { "." };
            format!("{indent}{}{separator} ", n.saturating_add(1))
        }
        Block::Quote => format!("{indent}> "),
        _ => return None,
    })
}

/// The block kinds the formatting shortcuts switch to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockFormat {
    Paragraph,
    Heading(u8),
    Bullet,
    Ordered,
    Task,
    Quote,
}

/// `line_text` turned into `format` (or back to a paragraph if it is
/// already that), keeping its indentation and text.
pub fn reformat(line_text: &str, format: BlockFormat) -> String {
    let line = recognise(line_text, false);
    let indent = " ".repeat(line.indent);
    let content = &line_text[line.content_start()..];
    let same = match (format, line.block) {
        (BlockFormat::Heading(a), Block::Heading(b)) => a == b,
        (BlockFormat::Bullet, Block::Bullet)
        | (BlockFormat::Ordered, Block::Ordered(_))
        | (BlockFormat::Task, Block::Task { .. })
        | (BlockFormat::Quote, Block::Quote)
        | (BlockFormat::Paragraph, _) => true,
        _ => false,
    };
    let marker = if same {
        String::new()
    } else {
        match format {
            BlockFormat::Paragraph => String::new(),
            BlockFormat::Heading(level) => format!("{} ", "#".repeat(usize::from(level))),
            BlockFormat::Bullet => "- ".to_owned(),
            BlockFormat::Ordered => "1. ".to_owned(),
            BlockFormat::Task => "- [ ] ".to_owned(),
            BlockFormat::Quote => "> ".to_owned(),
        }
    };
    format!("{indent}{marker}{content}")
}

/// `line_text` with its task box ticked or unticked; a line that is not a
/// task becomes one.
pub fn toggle_task(line_text: &str) -> String {
    let line = recognise(line_text, false);
    match line.block {
        Block::Task { checked } => {
            let box_at = line.marker.start + 2;
            let mut out = line_text.to_owned();
            out.replace_range(box_at..box_at + 3, if checked { "[ ]" } else { "[x]" });
            out
        }
        _ => reformat(line_text, BlockFormat::Task),
    }
}

/// The numbers the ordered items of `lines` should have: consecutive items
/// at the same indentation count up from the first one. Returns, for each
/// line whose number is wrong, its index and the right number.
pub fn renumber(texts: &[&str]) -> Vec<(usize, u32)> {
    let lines: Vec<Line> = {
        let mut in_code = false;
        texts
            .iter()
            .map(|t| {
                let line = recognise(t, in_code);
                if line.block == Block::Fence {
                    in_code = !in_code;
                }
                line
            })
            .collect()
    };
    let mut fixes = Vec::new();
    // (indent, next number) of the open lists, innermost last.
    let mut open: Vec<(usize, u32)> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        match line.block {
            Block::Ordered(n) => {
                open.retain(|(indent, _)| *indent <= line.indent);
                match open.last_mut() {
                    Some((indent, next)) if *indent == line.indent => {
                        if n != *next {
                            fixes.push((index, *next));
                        }
                        *next += 1;
                    }
                    _ => open.push((line.indent, n.saturating_add(1))),
                }
            }
            // Nested items and other list items keep the outer list going.
            Block::Bullet | Block::Task { .. } => {
                open.retain(|(indent, _)| *indent < line.indent);
            }
            _ if texts[index].trim().is_empty() => open.clear(),
            _ => open.retain(|(indent, _)| *indent < line.indent),
        }
    }
    fixes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks() {
        assert_eq!(recognise("## Titolo", false).block, Block::Heading(2));
        assert_eq!(recognise("## Titolo", false).marker, 0..3);
        assert_eq!(recognise("#### x", false).block, Block::Heading(3));
        assert_eq!(recognise("#hashtag", false).block, Block::Paragraph);
        assert_eq!(recognise("  - voce", false).block, Block::Bullet);
        assert_eq!(recognise("  - voce", false).marker, 2..4);
        assert_eq!(
            recognise("- [x] fatto", false).block,
            Block::Task { checked: true }
        );
        assert_eq!(recognise("- [ ] da fare", false).marker, 0..6);
        assert_eq!(
            recognise("- [ ]", false).block,
            Block::Task { checked: false }
        );
        assert_eq!(recognise("12. dodici", false).block, Block::Ordered(12));
        assert_eq!(recognise("3) tre", false).marker, 0..3);
        assert_eq!(recognise("> citazione", false).block, Block::Quote);
        assert_eq!(recognise("---", false).block, Block::Rule);
        assert_eq!(recognise("- -", false).block, Block::Bullet);
        assert_eq!(recognise("```rust", false).block, Block::Fence);
        assert_eq!(recognise("# no", true).block, Block::Code);
        assert_eq!(recognise("2026. anno", false).block, Block::Ordered(2026));
        assert_eq!(recognise("testo", false).content_start(), 0);
    }

    #[test]
    fn code_blocks_follow_fences() {
        let kinds: Vec<Block> = lines("a\n```\n# x\n```\n# y")
            .into_iter()
            .map(|l| l.block)
            .collect();
        assert_eq!(
            kinds,
            [
                Block::Paragraph,
                Block::Fence,
                Block::Code,
                Block::Fence,
                Block::Heading(1)
            ]
        );
    }

    fn styled(text: &str) -> Vec<(&str, u8)> {
        inline(text, 0)
            .runs()
            .into_iter()
            .map(|(r, s)| (&text[r], s))
            .collect()
    }

    #[test]
    fn emphasis_and_code() {
        use style::*;
        assert_eq!(
            styled("a **b** c"),
            [
                ("a ", 0),
                ("**", MARKER),
                ("b", BOLD),
                ("**", MARKER),
                (" c", 0)
            ]
        );
        assert_eq!(
            styled("*i* e ~~s~~"),
            [
                ("*", MARKER),
                ("i", ITALIC),
                ("*", MARKER),
                (" e ", 0),
                ("~~", MARKER),
                ("s", STRIKE),
                ("~~", MARKER)
            ]
        );
        assert_eq!(
            styled("`**x**`"),
            [("`", MARKER), ("**x**", CODE), ("`", MARKER)]
        );
        // Unclosed, spaced or inside words: plain.
        assert_eq!(styled("a **b"), [("a **b", 0)]);
        assert_eq!(styled("2 * 3 * 4"), [("2 * 3 * 4", 0)]);
        assert_eq!(styled("snake_case_name"), [("snake_case_name", 0)]);
        // Bold and italic together.
        let runs = styled("***x***");
        assert!(runs.contains(&("x", BOLD | ITALIC)), "{runs:?}");
    }

    #[test]
    fn links() {
        let text = "vedi [Lumen](https://example.com) ora";
        let found = inline(text, 0);
        assert_eq!(found.links, [(6..11, "https://example.com".to_owned())]);
        assert_eq!(found.link_at(7), Some("https://example.com"));
        assert_eq!(found.link_at(2), None);
        let markers: Vec<&str> = found.markers().into_iter().map(|r| &text[r]).collect();
        assert_eq!(markers, ["[", "](https://example.com)"]);
        assert_eq!(inline("[a] (b)", 0).links, []);
    }

    #[test]
    fn styles_start_after_the_marker() {
        // `* ` is a bullet, not an italic opener.
        let text = "* voce *corsivo*";
        let line = recognise(text, false);
        let found = inline(text, line.content_start());
        assert_eq!(found.styles[0], 0);
        assert_eq!(found.styles[9], style::ITALIC);
    }

    #[test]
    fn continuations() {
        let next = |t: &str| continuation(t, &recognise(t, false));
        assert_eq!(next("- a").as_deref(), Some("- "));
        assert_eq!(next("  * a").as_deref(), Some("  * "));
        assert_eq!(next("- [x] a").as_deref(), Some("- [ ] "));
        assert_eq!(next("9. a").as_deref(), Some("10. "));
        assert_eq!(next("1) a").as_deref(), Some("2) "));
        assert_eq!(next("> a").as_deref(), Some("> "));
        assert_eq!(next("a"), None);
    }

    #[test]
    fn reformatting() {
        assert_eq!(reformat("ciao", BlockFormat::Heading(1)), "# ciao");
        assert_eq!(reformat("# ciao", BlockFormat::Heading(1)), "ciao");
        assert_eq!(reformat("# ciao", BlockFormat::Heading(2)), "## ciao");
        assert_eq!(reformat("  - ciao", BlockFormat::Task), "  - [ ] ciao");
        assert_eq!(reformat("1. ciao", BlockFormat::Bullet), "- ciao");
        assert_eq!(reformat("> ciao", BlockFormat::Paragraph), "ciao");
        assert_eq!(toggle_task("- [ ] x"), "- [x] x");
        assert_eq!(toggle_task("- [x] x"), "- [ ] x");
        assert_eq!(toggle_task("x"), "- [ ] x");
    }

    #[test]
    fn renumbering() {
        assert_eq!(renumber(&["1. a", "1. b", "5. c"]), [(1, 2), (2, 3)]);
        assert_eq!(renumber(&["3. a", "4. b"]), []);
        // A nested list counts on its own; the outer one goes on after it.
        assert_eq!(
            renumber(&["1. a", "    1. x", "    1. y", "2. b", "9. c"]),
            [(2, 2), (4, 3)]
        );
        // A blank line ends a list.
        assert_eq!(renumber(&["1. a", "", "1. b"]), []);
    }
}
