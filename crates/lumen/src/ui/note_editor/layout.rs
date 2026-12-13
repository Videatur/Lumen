//! How a note is drawn: every line shaped and wrapped at the editor's
//! width, with its Markdown shown formatted (see
//! [`lumen_core::notes::markdown`]).
//!
//! Away from the cursor the syntax goes: heading marks and inline markers
//! (`**`, `` ` ``, `](url)`) are left out of the shaped text, so a line's
//! display text can be shorter than its source and offsets are mapped both
//! ways ([`Paragraph::to_display`], [`Paragraph::to_source`]). List bullets,
//! task boxes, quote marks and rules keep their width but are painted
//! over, so the text does not move when the line gets the cursor. On the
//! cursor's lines the syntax shows, dimmed, to be edited.

use std::ops::Range;

use gpui::{
    App, BorderStyle, Bounds, FontStyle, FontWeight, Hsla, PaintQuad, Pixels, Point, ShapedLine,
    SharedString, StrikethroughStyle, TextRun, UnderlineStyle, Window, WrappedLine, fill, point,
    px, quad, size, transparent_black,
};
use lumen_core::notes::markdown::{self, Block, Inline, style};

use super::{LINE_HEIGHT, NoteEditor, TEXT_SIZE, line_ranges};
use crate::ui::theme;

/// Width painted for a selected line break.
pub(super) const NEWLINE_WIDTH: f32 = 6.;
const CODE_SIZE: f32 = 13.5;
const CODE_LINE_HEIGHT: f32 = 21.;
/// Edge of a task's box.
const BOX_SIZE: f32 = 14.;

/// What is painted with a line, beside its text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Decoration {
    /// A dot over the `-` of a list item, at this x.
    Bullet(Pixels),
    /// A box over the `- [ ]` of a task.
    Task { x: Pixels, checked: bool },
    /// A bar over the `>` of a quote.
    Quote(Pixels),
    /// A line across, for `---`.
    Rule,
    /// The background of a code block line.
    Code,
}

/// One line of text (up to a `\n`), shaped and wrapped, as last painted.
pub(super) struct Paragraph {
    /// Byte offset of the line in the text.
    pub start: usize,
    /// Length of the line in the text (the shaped text can be shorter).
    pub source_len: usize,
    pub line: WrappedLine,
    /// Top of the line, from the top of the text.
    pub top: Pixels,
    pub line_height: Pixels,
    /// Where each row starts in the shaped text: 0, then one entry per
    /// wrap boundary.
    pub rows: Vec<usize>,
    /// Bytes of the line left out of the shaped text, sorted.
    pub hidden: Vec<Range<usize>>,
    /// Links, by their text's bytes in the line.
    pub links: Vec<(Range<usize>, String)>,
    pub decoration: Option<Decoration>,
}

impl Paragraph {
    /// Length of the shaped text.
    pub fn len(&self) -> usize {
        self.line.len()
    }

    /// Byte `index` of the line, in the shaped text.
    pub fn to_display(&self, index: usize) -> usize {
        let mut display = index;
        for hidden in &self.hidden {
            if index >= hidden.end {
                display -= hidden.len();
            } else if index > hidden.start {
                display -= index - hidden.start;
            }
        }
        display.min(self.len())
    }

    /// Byte `display` of the shaped text, in the line.
    pub fn to_source(&self, display: usize) -> usize {
        let mut source = display;
        for hidden in &self.hidden {
            if hidden.start <= source {
                source += hidden.len();
            } else {
                break;
            }
        }
        source.min(self.source_len)
    }

    /// The unwrapped x of byte `index` of the shaped text.
    pub fn unwrapped_x(&self, index: usize) -> Pixels {
        self.line.unwrapped_layout.x_for_index(index)
    }

    /// The row that byte `index` of the shaped text is on.
    pub fn row_of(&self, index: usize) -> usize {
        self.rows.partition_point(|&start| start <= index).max(1) - 1
    }

    pub fn row_end(&self, row: usize) -> usize {
        self.rows
            .get(row + 1)
            .copied()
            .unwrap_or_else(|| self.len())
    }

    /// The last byte of the shaped text still drawn on `row`: its end, or
    /// for a row that wraps, the character boundary just before the next.
    pub fn row_last(&self, row: usize) -> usize {
        let end = self.row_end(row);
        if row + 1 < self.rows.len() {
            self.line.text[..end]
                .char_indices()
                .last()
                .map_or(end, |(i, _)| i.max(self.rows[row]))
        } else {
            end
        }
    }

    pub fn height(&self) -> Pixels {
        self.line_height * self.rows.len()
    }

    /// The x of byte `display` of the shaped text on its row.
    pub fn x_on_row(&self, display: usize, row: usize) -> Pixels {
        self.unwrapped_x(display) - self.unwrapped_x(self.rows[row])
    }

    /// The bounds of the task box, from the top left of the text.
    pub fn task_box(&self) -> Option<(Bounds<Pixels>, bool)> {
        let Some(Decoration::Task { x, checked }) = self.decoration else {
            return None;
        };
        let y = self.top + (self.line_height - px(BOX_SIZE)) / 2.;
        Some((
            Bounds::new(point(x + px(1.), y), size(px(BOX_SIZE), px(BOX_SIZE))),
            checked,
        ))
    }
}

/// The text as last painted, laid out at the editor's width.
pub(super) struct Layout {
    pub paragraphs: Vec<Paragraph>,
    /// The text it was made of.
    pub version: u64,
    pub width: Pixels,
}

impl Layout {
    pub fn height(&self) -> Pixels {
        self.paragraphs
            .last()
            .map_or(px(LINE_HEIGHT), |p| p.top + p.height())
    }

    /// The paragraph that holds byte `offset` of the text.
    pub fn paragraph_of(&self, offset: usize) -> usize {
        self.paragraphs
            .partition_point(|p| p.start <= offset)
            .max(1)
            - 1
    }

    /// Where the cursor at `offset` is drawn (the top of its row, from the
    /// top left of the text) and how tall it is.
    pub fn caret(&self, offset: usize) -> (Point<Pixels>, Pixels) {
        let Some(paragraph) = self.paragraphs.get(self.paragraph_of(offset)) else {
            return (point(px(0.), px(0.)), px(LINE_HEIGHT));
        };
        let index = paragraph.to_display(offset.saturating_sub(paragraph.start));
        let row = paragraph.row_of(index);
        (
            point(
                paragraph.x_on_row(index, row),
                paragraph.top + paragraph.line_height * row,
            ),
            paragraph.line_height,
        )
    }

    pub fn point_for(&self, offset: usize) -> Point<Pixels> {
        self.caret(offset).0
    }

    /// The paragraph at height `y` (from the top of the text).
    fn paragraph_at(&self, y: Pixels) -> usize {
        self.paragraphs.partition_point(|p| p.top <= y).max(1) - 1
    }

    /// The byte offset closest to `position` (from the top left of the text).
    pub fn offset_for(&self, position: Point<Pixels>) -> usize {
        let Some(last) = self.paragraphs.last() else {
            return 0;
        };
        if position.y < px(0.) {
            return 0;
        }
        if position.y >= last.top + last.height() {
            return last.start + last.source_len;
        }
        let paragraph = &self.paragraphs[self.paragraph_at(position.y)];
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a non-negative row number"
        )]
        let row = (((position.y - paragraph.top) / paragraph.line_height).floor() as usize)
            .min(paragraph.rows.len() - 1);
        let index = Self::index_on_row(paragraph, row, position.x);
        paragraph.start + paragraph.to_source(index)
    }

    /// The paragraph and the byte of its line at `position`, if it is on
    /// some text (for links).
    pub fn line_index_at(&self, position: Point<Pixels>) -> Option<(&Paragraph, usize)> {
        let offset = self.offset_for(position);
        let paragraph = self
            .paragraphs
            .get(self.paragraph_at(position.y.max(px(0.))))?;
        (offset >= paragraph.start && offset <= paragraph.start + paragraph.source_len)
            .then(|| (paragraph, offset - paragraph.start))
    }

    /// The byte of `paragraph`'s shaped text on `row` closest to `x`.
    fn index_on_row(paragraph: &Paragraph, row: usize, x: Pixels) -> usize {
        let row_start = paragraph.rows[row];
        let target = x.max(px(0.)) + paragraph.unwrapped_x(row_start);
        let index = paragraph.line.unwrapped_layout.closest_index_for_x(target);
        index.clamp(row_start, paragraph.row_last(row))
    }

    /// The offset on the row `rows` rows above (negative) or below the
    /// one of `offset`, at `x`; `None` past the first or last row.
    pub fn offset_rows_away(&self, offset: usize, rows: isize, x: Pixels) -> Option<usize> {
        let mut index = self.paragraph_of(offset);
        let paragraph = self.paragraphs.get(index)?;
        let display = paragraph.to_display(offset.saturating_sub(paragraph.start));
        let mut row = paragraph.row_of(display).cast_signed() + rows;
        while row < 0 {
            index = index.checked_sub(1)?;
            row += self.paragraphs[index].rows.len().cast_signed();
        }
        loop {
            let paragraph = self.paragraphs.get(index)?;
            let count = paragraph.rows.len().cast_signed();
            if row < count {
                let display = Self::index_on_row(paragraph, row.cast_unsigned(), x);
                return Some(paragraph.start + paragraph.to_source(display));
            }
            row -= count;
            index += 1;
        }
    }

    /// The start and the last offset of the row of `offset`.
    pub fn row_bounds(&self, offset: usize) -> Option<(usize, usize)> {
        let paragraph = self.paragraphs.get(self.paragraph_of(offset))?;
        let display = paragraph.to_display(offset.saturating_sub(paragraph.start));
        let row = paragraph.row_of(display);
        Some((
            paragraph.start + paragraph.to_source(paragraph.rows[row]),
            paragraph.start + paragraph.to_source(paragraph.row_last(row)),
        ))
    }

    /// The task box at `position`, if any: the offset of its line.
    pub fn task_box_at(&self, position: Point<Pixels>) -> Option<usize> {
        self.paragraphs.iter().find_map(|p| {
            let (bounds, _) = p.task_box()?;
            // A little larger than drawn: easier to hit.
            let hit = Bounds::new(
                bounds.origin - point(px(3.), px(3.)),
                bounds.size + size(px(6.), px(6.)),
            );
            hit.contains(&position).then_some(p.start)
        })
    }
}

/// How a line is drawn, from its kind.
struct LineLook {
    font_size: Pixels,
    line_height: Pixels,
    bold: bool,
    italic: bool,
    code: bool,
    color: Hsla,
}

fn look(block: Block) -> LineLook {
    let normal = LineLook {
        font_size: px(TEXT_SIZE),
        line_height: px(LINE_HEIGHT),
        bold: false,
        italic: false,
        code: false,
        color: theme::text().into(),
    };
    match block {
        Block::Heading(level) => {
            let (font_size, line_height) = match level {
                1 => (24., 34.),
                2 => (20., 29.),
                _ => (17., 25.),
            };
            LineLook {
                font_size: px(font_size),
                line_height: px(line_height),
                bold: true,
                ..normal
            }
        }
        Block::Code | Block::Fence => LineLook {
            font_size: px(CODE_SIZE),
            line_height: px(CODE_LINE_HEIGHT),
            code: true,
            ..normal
        },
        Block::Quote => LineLook {
            italic: true,
            color: theme::quote().into(),
            ..normal
        },
        _ => normal,
    }
}

/// Shapes every line of `editor`'s text at `width`.
pub(super) fn lay_out(editor: &NoteEditor, width: Pixels, window: &Window) -> Layout {
    let base = window.text_style().font();
    let content = &editor.content;
    let active = editor.active_lines();
    let mut top = px(0.);
    let blocks = markdown::lines(content);
    let paragraphs = line_ranges(content)
        .into_iter()
        .zip(blocks)
        .enumerate()
        .map(|(index, (range, md))| {
            let text = &content[range.clone()];
            let is_active = active.contains(&index);
            let look = look(md.block);
            let inline = match md.block {
                Block::Code | Block::Fence | Block::Rule => Inline {
                    styles: vec![0; text.len()],
                    links: Vec::new(),
                },
                _ => markdown::inline(text, md.content_start()),
            };
            let mut hidden = Vec::new();
            if !is_active {
                if matches!(md.block, Block::Heading(_)) {
                    hidden.push(md.marker.clone());
                }
                hidden.extend(inline.markers());
                hidden.sort_by_key(|r| r.start);
            }
            let marked = editor
                .marked_range
                .clone()
                .filter(|m| m.start >= range.start && m.end <= range.end)
                .map(|m| m.start - range.start..m.end - range.start);
            let (display, runs) = runs(
                text,
                &md,
                &inline,
                &hidden,
                is_active,
                &look,
                &base,
                marked.as_ref(),
            );
            let line = window
                .text_system()
                .shape_text(
                    SharedString::from(display),
                    look.font_size,
                    &runs,
                    Some(width),
                    None,
                )
                .ok()
                .and_then(|lines| lines.into_iter().next())
                .unwrap_or_default();
            let rows: Vec<usize> = std::iter::once(0)
                .chain(line.wrap_boundaries().iter().map(|boundary| {
                    line.unwrapped_layout.runs[boundary.run_ix].glyphs[boundary.glyph_ix].index
                }))
                .collect();
            let marker_x = line.unwrapped_layout.x_for_index(md.marker.start);
            let decoration = match md.block {
                Block::Code | Block::Fence => Some(Decoration::Code),
                _ if is_active => None,
                Block::Bullet => Some(Decoration::Bullet(marker_x)),
                Block::Task { checked } => Some(Decoration::Task {
                    x: marker_x,
                    checked,
                }),
                Block::Quote => Some(Decoration::Quote(marker_x)),
                Block::Rule => Some(Decoration::Rule),
                _ => None,
            };
            let paragraph = Paragraph {
                start: range.start,
                source_len: text.len(),
                line,
                top,
                line_height: look.line_height,
                rows,
                hidden,
                links: inline.links,
                decoration,
            };
            top += paragraph.height();
            paragraph
        })
        .collect();
    Layout {
        paragraphs,
        version: editor.version,
        width,
    }
}

/// The shaped text of a line (without its hidden bytes) and its runs.
#[allow(clippy::too_many_arguments, reason = "the parts of one line")]
fn runs(
    text: &str,
    md: &markdown::Line,
    inline: &Inline,
    hidden: &[Range<usize>],
    active: bool,
    look: &LineLook,
    base: &gpui::Font,
    marked: Option<&Range<usize>>,
) -> (String, Vec<TextRun>) {
    let muted: Hsla = theme::muted().into();
    let checked = matches!(md.block, Block::Task { checked: true });
    let painted_over = !active
        && matches!(
            md.block,
            Block::Bullet | Block::Task { .. } | Block::Quote | Block::Rule
        );
    // What each byte looks like.
    let byte_look = |i: usize| -> (u8, u8) {
        let in_marker = md.marker.contains(&i);
        // 0 text, 1 dimmed syntax, 2 invisible.
        let kind = if in_marker && painted_over {
            2
        } else if in_marker && !active && matches!(md.block, Block::Ordered(_)) {
            0
        } else {
            u8::from(in_marker || inline.styles[i] & style::MARKER != 0)
        };
        (inline.styles[i], kind)
    };
    let mut display = String::with_capacity(text.len());
    let mut runs: Vec<TextRun> = Vec::new();
    let mut last: Option<(u8, u8, bool)> = None;
    let mut hidden_iter = hidden.iter().peekable();
    for (i, ch) in text.char_indices() {
        while hidden_iter.peek().is_some_and(|h| h.end <= i) {
            hidden_iter.next();
        }
        if hidden_iter.peek().is_some_and(|h| h.contains(&i)) {
            continue;
        }
        let (bits, kind) = byte_look(i);
        let in_ime = marked.is_some_and(|m| m.contains(&i));
        let key = (bits, kind, in_ime);
        display.push(ch);
        if last == Some(key)
            && let Some(run) = runs.last_mut()
        {
            run.len += ch.len_utf8();
            continue;
        }
        last = Some(key);
        let mut font = base.clone();
        if look.code || bits & style::CODE != 0 {
            font.family = theme::CODE_FONT_FAMILY.into();
        }
        if look.bold || bits & style::BOLD != 0 {
            font.weight = FontWeight::BOLD;
        }
        if look.italic || bits & style::ITALIC != 0 {
            font.style = FontStyle::Italic;
        }
        let in_content = i >= md.content_start();
        let color = match kind {
            2 => transparent_black(),
            1 => muted,
            _ if bits & style::LINK != 0 => theme::accent().into(),
            _ if checked && in_content => muted,
            _ if md.block == Block::Fence => muted,
            _ => look.color,
        };
        let strike = bits & style::STRIKE != 0 || (checked && in_content && kind == 0);
        runs.push(TextRun {
            len: ch.len_utf8(),
            font,
            color,
            background_color: (bits & style::CODE != 0 && kind == 0)
                .then(|| theme::code_background().into()),
            underline: (bits & style::LINK != 0 || in_ime).then(|| UnderlineStyle {
                color: Some(color),
                thickness: px(1.),
                wavy: false,
            }),
            strikethrough: strike.then(|| StrikethroughStyle {
                thickness: px(1.),
                color: Some(color),
            }),
        });
    }
    (display, runs)
}

/// The highlight of `selected`, row by row, on the rows that are visible.
pub(super) fn selection_quads(
    layout: &Layout,
    selected: &Range<usize>,
    origin: Point<Pixels>,
    scroll_y: Pixels,
    height: Pixels,
) -> Vec<PaintQuad> {
    let mut quads = Vec::new();
    for paragraph in &layout.paragraphs {
        let end = paragraph.start + paragraph.source_len;
        if end < selected.start || paragraph.start > selected.end {
            continue;
        }
        if paragraph.top > scroll_y + height || paragraph.top + paragraph.height() < scroll_y {
            continue;
        }
        let line_height = paragraph.line_height;
        // The selection in the shaped text of this line.
        let clamp = |offset: usize| offset.clamp(paragraph.start, end) - paragraph.start;
        let from = paragraph.to_display(clamp(selected.start));
        let to = paragraph.to_display(clamp(selected.end));
        let break_selected = selected.end > end;
        for row in 0..paragraph.rows.len() {
            let (row_start, row_end) = (paragraph.rows[row], paragraph.row_end(row));
            let last_row = row + 1 == paragraph.rows.len();
            if to < row_start || from > row_end || (!last_row && from == row_end) {
                continue;
            }
            let x0 = if from > row_start {
                paragraph.x_on_row(from, row)
            } else {
                px(0.)
            };
            let mut x1 = paragraph.x_on_row(to.min(row_end), row);
            if last_row && break_selected {
                x1 += px(NEWLINE_WIDTH);
            }
            if !last_row && to > row_end {
                x1 = paragraph.x_on_row(row_end, row);
            }
            if x1 <= x0 {
                continue;
            }
            let y = paragraph.top + line_height * row;
            quads.push(fill(
                Bounds::from_corners(origin + point(x0, y), origin + point(x1, y + line_height)),
                theme::selected(),
            ));
        }
    }
    quads
}

/// What the decorations need that is shaped once per paint.
pub(super) struct Glyphs {
    check: Option<ShapedLine>,
}

impl Glyphs {
    pub fn new(window: &Window) -> Self {
        let text: SharedString = "✓".into();
        let runs = [TextRun {
            len: text.len(),
            font: window.text_style().font(),
            color: theme::on_accent().into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }];
        Self {
            check: Some(window.text_system().shape_line(text, px(11.), &runs, None)),
        }
    }
}

/// Paints the code backgrounds (under the text).
pub(super) fn paint_backgrounds(
    layout: &Layout,
    origin: Point<Pixels>,
    visible: Range<Pixels>,
    window: &mut Window,
) {
    for paragraph in visible_paragraphs(layout, &visible) {
        if paragraph.decoration == Some(Decoration::Code) {
            window.paint_quad(fill(
                Bounds::new(
                    origin + point(px(-6.), paragraph.top),
                    size(layout.width + px(12.), paragraph.height()),
                ),
                theme::code_background(),
            ));
        }
    }
}

/// Paints bullets, task boxes, quote bars and rules (over the text).
pub(super) fn paint_decorations(
    layout: &Layout,
    glyphs: &Glyphs,
    origin: Point<Pixels>,
    visible: Range<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    for paragraph in visible_paragraphs(layout, &visible) {
        let middle = paragraph.top + paragraph.line_height / 2.;
        match paragraph.decoration {
            Some(Decoration::Bullet(x)) => {
                let dot = px(5.);
                window.paint_quad(
                    fill(
                        Bounds::new(
                            origin + point(x + px(1.5), middle - dot / 2.),
                            size(dot, dot),
                        ),
                        theme::text(),
                    )
                    .corner_radii(dot / 2.),
                );
            }
            Some(Decoration::Task { checked, .. }) => {
                let Some((bounds, _)) = paragraph.task_box() else {
                    continue;
                };
                let bounds = Bounds::new(origin + bounds.origin, bounds.size);
                if checked {
                    window.paint_quad(fill(bounds, theme::accent()).corner_radii(px(3.)));
                    if let Some(check) = &glyphs.check {
                        let at = point(
                            bounds.center().x - check.width / 2.,
                            bounds.origin.y - px(1.),
                        );
                        let _ =
                            check.paint(at, px(BOX_SIZE), gpui::TextAlign::Left, None, window, cx);
                    }
                } else {
                    window.paint_quad(quad(
                        bounds,
                        px(3.),
                        transparent_black(),
                        px(1.5),
                        theme::muted(),
                        BorderStyle::default(),
                    ));
                }
            }
            Some(Decoration::Quote(x)) => {
                window.paint_quad(
                    fill(
                        Bounds::new(
                            origin + point(x + px(1.), paragraph.top + px(2.)),
                            size(px(3.), paragraph.height() - px(4.)),
                        ),
                        theme::quote_bar(),
                    )
                    .corner_radii(px(1.5)),
                );
            }
            Some(Decoration::Rule) => {
                window.paint_quad(fill(
                    Bounds::new(origin + point(px(0.), middle), size(layout.width, px(1.))),
                    theme::rule(),
                ));
            }
            Some(Decoration::Code) | None => {}
        }
    }
}

fn visible_paragraphs<'a>(
    layout: &'a Layout,
    visible: &'a Range<Pixels>,
) -> impl Iterator<Item = &'a Paragraph> + 'a {
    layout
        .paragraphs
        .iter()
        .filter(move |p| p.top + p.height() >= visible.start && p.top <= visible.end)
}
