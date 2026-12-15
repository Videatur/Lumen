//! The notes and the snippets listed inside the launcher, like Raycast's:
//! the list on the left (notes by day, the most recently changed first;
//! snippets by name), the selected one on the right drawn on the window's
//! own background (a note with its Markdown formatting, a snippet's code),
//! with "Information" below it, like the clipboard history.
//!
//! Notes: <kbd>Enter</kbd> opens the note in the notes window,
//! <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies its text, <kbd>Ctrl</kbd>+<kbd>N</kbd>
//! writes a new one, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd> moves it
//! to "recently deleted". Snippets: <kbd>Enter</kbd> copies,
//! <kbd>Ctrl</kbd>+<kbd>E</kbd> edits, <kbd>Ctrl</kbd>+<kbd>N</kbd> creates,
//! <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd> deletes (pressed twice).

use gpui::{
    AnyElement, Context, Focusable as _, IntoElement, ParentElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use jiff::tz::TimeZone;
use lumen_core::clipboard::{self as clip_text, Day};
use lumen_core::notes::{self, Note};
use lumen_core::sections::Section;
use lumen_core::snippets::Snippet;
use lumen_core::{Action, ItemKind, NoteCommand, SearchItem, SnippetCommand, i18n};

use super::{EditItem, Launcher, NewItem, clipboard};
use crate::state::AppState;
use crate::ui::text_input::TextInput;
use crate::ui::theme;

/// Lines of a note or snippet drawn at most in the panel.
const PANEL_LINES: usize = 40;

/// What the launcher lists instead of the search results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Library {
    Notes,
    Snippets,
}

/// The list shown, and the row to select once it is listed.
#[derive(Debug, Default)]
pub(super) struct LibraryState {
    pub(super) shown: Option<Library>,
    /// Result id of the row to select when the list is next built.
    select: Option<String>,
}

impl Library {
    /// The tag before the query.
    fn tag(self) -> String {
        match self {
            Self::Notes => format!("📝 {}", notes::text().section),
            Self::Snippets => format!("📋 {}", i18n::t().snippets.section),
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Self::Notes => notes::text().search_placeholder,
            Self::Snippets => i18n::t().snippets.search_placeholder,
        }
    }

    /// The keys of the footer: navigation and Esc first and last.
    pub(super) fn footer(self) -> &'static str {
        match self {
            Self::Notes => notes::text().list_footer,
            Self::Snippets => i18n::t().snippets.manage_footer,
        }
    }
}

impl Launcher {
    pub(super) fn library(&self) -> Option<Library> {
        self.library.shown
    }

    /// Lists the notes or the snippets instead of the search results, with
    /// an empty query (any tag is removed); `select` is the result id of
    /// the row to select.
    pub(super) fn open_library(
        &mut self,
        library: Library,
        select: Option<String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.settings = None;
        self.snippets = None;
        self.clipboard = false;
        self.date = None;
        self.filter = None;
        self.folder = None;
        self.folder_name = None;
        self.quicklink = None;
        self.library = LibraryState {
            shown: Some(library),
            select,
        };
        self.items.clear();
        self.selected = 0;
        self.input.update(cx, |input, cx| {
            input.set_placeholder(library.placeholder(), cx);
            input.set_suffix(None, cx);
        });
        self.input.update(cx, TextInput::clear);
        self.query.clear();
        self.show_library(cx);
        window.focus(&self.input.focus_handle(cx), cx);
    }

    /// Back to the ordinary search.
    pub(super) fn close_library(&mut self, cx: &mut Context<'_, Self>) {
        if self.library.shown.take().is_none() {
            return;
        }
        self.sections.clear();
        self.items.clear();
        self.selected = 0;
        self.input.update(cx, |input, cx| {
            input.set_placeholder(i18n::t().placeholder, cx);
        });
        self.input.update(cx, TextInput::clear);
        let query = self.query.clone();
        self.set_query(query, cx);
    }

    /// The notes or snippets matching the query; the selection stays on
    /// the same row when it is still listed.
    pub(super) fn show_library(&mut self, cx: &mut Context<'_, Self>) {
        let Some(library) = self.library.shown else {
            return;
        };
        let selected_id = self
            .library
            .select
            .take()
            .or_else(|| self.items.get(self.selected).map(|i| i.id.clone()));
        self.fast_items.clear();
        self.file_items.clear();
        self.content_items.clear();
        self.conversion = None;
        self.clocks.clear();
        let state = cx.global::<AppState>();
        self.sections = match library {
            Library::Notes => {
                let notes = state.notes.store.listed(&self.query);
                if notes.is_empty() {
                    vec![create_section(library)]
                } else {
                    note_sections(&notes, clip_text::now_ms(), &TimeZone::system())
                }
            }
            Library::Snippets => {
                let snippets = state.snippets.store.matching(&self.query);
                if snippets.is_empty() {
                    vec![create_section(library)]
                } else {
                    vec![Section {
                        title: i18n::t().snippets.section,
                        items: snippets.iter().map(snippet_row).collect(),
                    }]
                }
            }
        };
        self.items = self
            .sections
            .iter()
            .flat_map(|s| s.items.iter().cloned())
            .collect();
        self.selected = selected_id
            .and_then(|id| self.items.iter().position(|i| i.id == id))
            .unwrap_or(0);
        self.scroll.scroll_to_item(self.row_of(self.selected));
        self.update_preview(cx);
        cx.notify();
    }

    pub(super) fn on_new_item(
        &mut self,
        _: &NewItem,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_in_snippets() {
            self.library_new(window, cx);
        }
    }

    pub(super) fn on_edit_item(
        &mut self,
        _: &EditItem,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_in_snippets() {
            self.library_edit(window, cx);
        }
    }

    /// <kbd>Ctrl</kbd>+<kbd>N</kbd>: a new note in the notes window, or the
    /// form of a new snippet.
    fn library_new(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.library.shown {
            Some(Library::Notes) => {
                window.remove_window();
                cx.defer(|cx| super::super::notes::open(super::super::notes::Target::New, cx));
            }
            Some(Library::Snippets) => self.open_snippet_editor(None, true, window, cx),
            None => {}
        }
    }

    /// <kbd>Ctrl</kbd>+<kbd>E</kbd>: the selected snippet in its form; a
    /// note opens in the notes window, like <kbd>Enter</kbd>.
    fn library_edit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(item) = self.items.get(self.selected) else {
            return;
        };
        match (self.library.shown, &item.action) {
            (Some(Library::Snippets), Action::CopyToClipboard(_)) => {
                let snippet = cx.global::<AppState>().snippets.store.get(&item.title);
                if let Some(snippet) = snippet {
                    self.open_snippet_editor(Some(snippet), true, window, cx);
                }
            }
            (Some(Library::Notes), Action::OpenNote(_)) => self.confirm(false, window, cx),
            _ => {}
        }
    }

    /// <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd>: the note goes to
    /// "recently deleted" (the notes window can bring it back); a snippet
    /// is deleted for good, so the first press only asks.
    pub(super) fn library_delete(&mut self, cx: &mut Context<'_, Self>) {
        let Some(item) = self.items.get(self.selected).cloned() else {
            return;
        };
        match (self.library.shown, &item.action) {
            (Some(Library::Notes), Action::OpenNote(id)) => {
                let notes = &cx.global::<AppState>().notes;
                if notes.store.delete(id, notes::now())
                    && let Some(saver) = &notes.saver
                {
                    saver.save_index(&notes.store);
                }
            }
            (Some(Library::Snippets), Action::CopyToClipboard(_)) => {
                if self.pending_confirmation.as_deref() != Some(item.id.as_str()) {
                    self.pending_confirmation = Some(item.id);
                    cx.notify();
                    return;
                }
                self.pending_confirmation = None;
                cx.global::<AppState>().snippets.store.remove(&item.title);
                self.persist_snippets(cx);
            }
            _ => return,
        }
        // The next row takes the deleted one's place.
        self.library.select = self
            .items
            .get(self.selected + 1)
            .or_else(|| self.selected.checked_sub(1).and_then(|i| self.items.get(i)))
            .map(|i| i.id.clone());
        self.show_library(cx);
    }

    /// The actions of the lists that differ from the search's; `false`
    /// for any other.
    pub(super) fn library_confirm(
        &mut self,
        action: &Action,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        match (self.library.shown, action) {
            // "Create a snippet" in the empty list: the form, back to the list.
            (Some(Library::Snippets), Action::Snippets(SnippetCommand::Create)) => {
                self.open_snippet_editor(None, true, window, cx);
                true
            }
            _ => false,
        }
    }

    /// The label of the list's tag.
    pub(super) fn library_tag(&self) -> Option<String> {
        self.library.shown.map(Library::tag)
    }
}

/// The only row of an empty list: create the first note or snippet.
fn create_section(library: Library) -> Section {
    let (section, id, title, subtitle, action) = match library {
        Library::Notes => {
            let t = notes::text();
            (
                t.section,
                format!("notes:{}", NoteCommand::Create.id()),
                NoteCommand::Create.title(),
                t.create_subtitle,
                Action::Notes(NoteCommand::Create),
            )
        }
        Library::Snippets => {
            let s = &i18n::t().snippets;
            (
                s.section,
                format!("snippets:{}", SnippetCommand::Create.id()),
                SnippetCommand::Create.title(),
                s.create_subtitle,
                Action::Snippets(SnippetCommand::Create),
            )
        }
    };
    Section {
        title: section,
        items: vec![SearchItem {
            id,
            title: title.to_owned(),
            subtitle: subtitle.to_owned(),
            kind: ItemKind::Command,
            action,
            secondary_action: None,
            score: 0,
        }],
    }
}

/// A note of the list: Enter opens it, Ctrl+Enter copies its text.
fn note_row(note: &Note) -> SearchItem {
    SearchItem {
        id: note.result_id(),
        title: note.display_title(),
        subtitle: note.excerpt(),
        kind: ItemKind::Note,
        action: Action::OpenNote(note.id.clone()),
        secondary_action: Some(Action::CopyToClipboard(note.text.clone())),
        score: 0,
    }
}

/// A snippet of the list: Enter copies it, like in the search.
fn snippet_row(snippet: &Snippet) -> SearchItem {
    SearchItem {
        id: snippet.id(),
        title: snippet.name.clone(),
        subtitle: snippet.first_line().chars().take(120).collect(),
        kind: ItemKind::Snippet,
        action: Action::CopyToClipboard(snippet.code.clone()),
        secondary_action: None,
        score: 0,
    }
}

/// Today, Yesterday, Earlier, by when each note was last changed; the
/// notes keep their order (most recent first).
fn note_sections(notes: &[Note], now_ms: i64, zone: &TimeZone) -> Vec<Section> {
    let mut sections: Vec<(Day, Section)> = Vec::new();
    for note in notes {
        let day = Day::of(note.modified.saturating_mul(1000), now_ms, zone);
        match sections.last_mut() {
            Some((last, section)) if *last == day => section.items.push(note_row(note)),
            _ => sections.push((
                day,
                Section {
                    title: day.title(),
                    items: vec![note_row(note)],
                },
            )),
        }
    }
    sections.into_iter().map(|(_, s)| s).collect()
}

/// Characters, words and lines of a text, as the information shows them.
fn counts(text: &str) -> [String; 3] {
    let count = |n: usize| i18n::format_integer(u64::try_from(n).unwrap_or(u64::MAX));
    [
        count(text.chars().count()),
        count(text.split_whitespace().count()),
        count(text.lines().count()),
    ]
}

/// When a note was created or changed, like the clipboard's "Copied".
fn when(unix_seconds: i64) -> String {
    clip_text::format_copied_at(
        unix_seconds.saturating_mul(1000),
        clip_text::now_ms(),
        &TimeZone::system(),
    )
}

/// The panel right of the list: the content on top, then "Information".
fn panel(content: AnyElement, rows: Vec<(&'static str, AnyElement)>) -> AnyElement {
    div()
        .w(px(theme::DETAIL_WIDTH))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(theme::divider())
        .flex()
        .flex_col()
        .px_5()
        .pt_4()
        .gap_4()
        .pb_2()
        .child(content)
        .child(clipboard::information(rows))
        .into_any_element()
}

/// The note as the notes window shows it away from the cursor, on the
/// window's background, then its title, size and dates.
pub(super) fn render_note_panel(note: &Note) -> AnyElement {
    let c = clip_text::text();
    let m = i18n::t();
    let [characters, words, _] = counts(&note.text);
    let content = clipboard::content_box()
        .text_size(px(14.))
        .line_height(px(21.))
        .children(markdown_preview(&note.text, PANEL_LINES))
        .into_any_element();
    let rows = vec![
        (
            notes::text().title_label,
            clipboard::fact_value(note.display_title()),
        ),
        (c.characters, clipboard::fact_value(characters)),
        (c.words, clipboard::fact_value(words)),
        (m.label_created, clipboard::fact_value(when(note.created))),
        (m.label_modified, clipboard::fact_value(when(note.modified))),
    ];
    panel(content, rows)
}

/// The snippet's code on the window's background, then its name and size.
pub(super) fn render_snippet_panel(item: &SearchItem) -> AnyElement {
    let code = match &item.action {
        Action::CopyToClipboard(code) => code.as_str(),
        _ => "",
    };
    let c = clip_text::text();
    let [characters, words, lines] = counts(code);
    let more = code.lines().count() > PANEL_LINES;
    let rows = code.lines().take(PANEL_LINES).map(|line| {
        let line = if line.is_empty() { " " } else { line };
        div()
            .flex_none()
            .overflow_hidden()
            .whitespace_nowrap()
            .child(line.replace('\t', "    "))
    });
    let content = clipboard::content_box()
        .font_family(theme::CODE_FONT_FAMILY)
        .text_size(px(13.))
        .line_height(px(19.))
        .children(rows)
        .when(more, |d| {
            d.child(div().text_color(theme::muted()).child("…"))
        })
        .into_any_element();
    let info = vec![
        (
            i18n::t().snippets.name_label,
            clipboard::fact_value(item.title.clone()),
        ),
        (c.lines, clipboard::fact_value(lines)),
        (c.characters, clipboard::fact_value(characters)),
        (c.words, clipboard::fact_value(words)),
    ];
    panel(content, info)
}

/// The first `max` lines of a note, drawn like the editor shows them away
/// from the cursor: Markdown syntax hidden, headings larger, list bullets
/// and task boxes, quotes with a bar, code in a monospace box.
fn markdown_preview(text: &str, max: usize) -> Vec<AnyElement> {
    use gpui::{FontWeight, StyledText};
    use lumen_core::notes::markdown::{self, Block};

    let muted: gpui::Hsla = theme::muted().into();
    let mut rows = Vec::new();
    for (line, md) in text.split('\n').zip(markdown::lines(text)).take(max) {
        let indent = px(8. * f32::from(u16::try_from(md.indent / 2).unwrap_or(8)));
        match md.block {
            Block::Fence => continue,
            Block::Rule => {
                rows.push(
                    div()
                        .flex_none()
                        .py_2()
                        .child(div().h(px(1.)).bg(theme::rule()))
                        .into_any_element(),
                );
                continue;
            }
            Block::Code => {
                let code = if line.is_empty() { " " } else { line };
                rows.push(
                    div()
                        .flex_none()
                        .px_2()
                        .bg(theme::code_background())
                        .font_family(theme::CODE_FONT_FAMILY)
                        .text_size(px(12.5))
                        .child(code.to_owned())
                        .into_any_element(),
                );
                continue;
            }
            _ => {}
        }
        let (shown, highlights) = shown_text(line, &md);
        let checked = matches!(md.block, Block::Task { checked: true });
        let body = div()
            .flex_1()
            .min_w_0()
            .child(StyledText::new(shown).with_highlights(highlights));
        let marker = match md.block {
            Block::Bullet => Some("•".to_owned()),
            Block::Task { checked } => Some(if checked { "☑" } else { "☐" }.to_owned()),
            Block::Ordered(n) => Some(format!("{n}.")),
            _ => None,
        };
        let row = div().flex_none().flex().gap_2().pl(indent);
        let row = match md.block {
            Block::Heading(level) => row.child(
                body.text_size(px(match level {
                    1 => 22.,
                    2 => 18.,
                    _ => 15.5,
                }))
                .line_height(px(match level {
                    1 => 32.,
                    2 => 27.,
                    _ => 23.,
                }))
                .font_weight(FontWeight::SEMIBOLD),
            ),
            Block::Quote => row.child(
                body.border_l_2()
                    .border_color(theme::quote_bar())
                    .pl_2()
                    .italic()
                    .text_color(theme::quote()),
            ),
            _ => row
                .when_some(marker, |row, marker| {
                    row.child(
                        div()
                            .flex_none()
                            .text_color(if checked {
                                muted
                            } else {
                                theme::accent().into()
                            })
                            .child(marker),
                    )
                })
                .child(body),
        };
        rows.push(row.into_any_element());
    }
    rows
}

/// The text of a note line without its Markdown syntax, and the styles of
/// what is left.
fn shown_text(
    line: &str,
    md: &notes::markdown::Line,
) -> (String, Vec<(std::ops::Range<usize>, gpui::HighlightStyle)>) {
    use gpui::{FontStyle, FontWeight, HighlightStyle, StrikethroughStyle, UnderlineStyle};
    use lumen_core::notes::markdown::{self, Block, style};

    let inline = markdown::inline(line, md.content_start());
    let mut shown = String::new();
    let mut highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    let muted: gpui::Hsla = theme::muted().into();
    for (range, bits) in inline.runs() {
        if range.end <= md.content_start() || bits & style::MARKER != 0 {
            continue;
        }
        let range = range.start.max(md.content_start())..range.end;
        let start = shown.len();
        shown.push_str(&line[range]);
        let mut h = HighlightStyle::default();
        if bits & style::BOLD != 0 {
            h.font_weight = Some(FontWeight::BOLD);
        }
        if bits & style::ITALIC != 0 {
            h.font_style = Some(FontStyle::Italic);
        }
        if bits & style::STRIKE != 0 {
            h.strikethrough = Some(StrikethroughStyle {
                thickness: px(1.),
                color: None,
            });
        }
        if bits & style::CODE != 0 {
            h.background_color = Some(theme::code_background().into());
        }
        if bits & style::LINK != 0 {
            h.color = Some(theme::accent().into());
            h.underline = Some(UnderlineStyle {
                thickness: px(1.),
                color: None,
                wavy: false,
            });
        }
        if h != HighlightStyle::default() {
            highlights.push((start..shown.len(), h));
        }
    }
    let checked = matches!(md.block, Block::Task { checked: true });
    if checked {
        highlights = vec![(
            0..shown.len(),
            HighlightStyle {
                color: Some(muted),
                strikethrough: Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                }),
                ..HighlightStyle::default()
            },
        )];
    }
    if shown.trim().is_empty() {
        " ".clone_into(&mut shown);
        highlights.clear();
    }
    (shown, highlights)
}
