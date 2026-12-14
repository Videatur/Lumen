//! The text editor of the notes window: several lines in the interface
//! font, wrapped to the width of the window, with IME support, undo and
//! redo. Built like [`super::code_input`], but each line (paragraph) is
//! shaped with a wrap width, so one line of text can take several rows.
//!
//! The text is Markdown, edited as plain text; the notes window saves it
//! when it changes ([`EditorChanged`]).

use std::ops::Range;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ScrollEvent, SharedString, Style, TextRun, UTF16Selection, Window, WrappedLine, actions, div,
    fill, point, prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation as _;

use super::theme;

mod commands;
mod layout;

pub use commands::{
    Bold, BulletList, CodeBlock, Heading1, Heading2, Heading3, InlineCode, Italic, Link,
    OrderedList, Paragraph, Quote, Strikethrough, TaskList,
};

use layout::{Glyphs, Layout, NEWLINE_WIDTH};

actions!(
    note_editor,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Left,
        Right,
        WordLeft,
        WordRight,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectUp,
        SelectDown,
        SelectAll,
        Home,
        End,
        SelectHome,
        SelectEnd,
        DocumentStart,
        DocumentEnd,
        SelectDocumentStart,
        SelectDocumentEnd,
        PageUp,
        PageDown,
        Newline,
        Indent,
        Outdent,
        Paste,
        Cut,
        Copy,
        Undo,
        Redo,
    ]
);

const CONTEXT: &str = "NoteEditor";
pub const TEXT_SIZE: f32 = 15.;
pub const LINE_HEIGHT: f32 = 23.;
/// What Tab inserts, and Shift+Tab takes away.
const INDENT: &str = "    ";
/// Room left under the last line, so it is not glued to the bottom.
const BOTTOM_MARGIN: f32 = 2. * LINE_HEIGHT;
/// Keystrokes closer than this are undone together.
const UNDO_GROUP: Duration = Duration::from_millis(1000);
const UNDO_LIMIT: usize = 500;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some(CONTEXT)),
        KeyBinding::new("shift-backspace", Backspace, Some(CONTEXT)),
        KeyBinding::new("delete", Delete, Some(CONTEXT)),
        KeyBinding::new("ctrl-backspace", DeleteWordLeft, Some(CONTEXT)),
        KeyBinding::new("ctrl-delete", DeleteWordRight, Some(CONTEXT)),
        KeyBinding::new("left", Left, Some(CONTEXT)),
        KeyBinding::new("right", Right, Some(CONTEXT)),
        KeyBinding::new("ctrl-left", WordLeft, Some(CONTEXT)),
        KeyBinding::new("ctrl-right", WordRight, Some(CONTEXT)),
        KeyBinding::new("up", Up, Some(CONTEXT)),
        KeyBinding::new("down", Down, Some(CONTEXT)),
        KeyBinding::new("shift-left", SelectLeft, Some(CONTEXT)),
        KeyBinding::new("shift-right", SelectRight, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, Some(CONTEXT)),
        KeyBinding::new("shift-up", SelectUp, Some(CONTEXT)),
        KeyBinding::new("shift-down", SelectDown, Some(CONTEXT)),
        KeyBinding::new("ctrl-a", SelectAll, Some(CONTEXT)),
        KeyBinding::new("home", Home, Some(CONTEXT)),
        KeyBinding::new("end", End, Some(CONTEXT)),
        KeyBinding::new("shift-home", SelectHome, Some(CONTEXT)),
        KeyBinding::new("shift-end", SelectEnd, Some(CONTEXT)),
        KeyBinding::new("ctrl-home", DocumentStart, Some(CONTEXT)),
        KeyBinding::new("ctrl-end", DocumentEnd, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-home", SelectDocumentStart, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-end", SelectDocumentEnd, Some(CONTEXT)),
        KeyBinding::new("pageup", PageUp, Some(CONTEXT)),
        KeyBinding::new("pagedown", PageDown, Some(CONTEXT)),
        KeyBinding::new("enter", Newline, Some(CONTEXT)),
        KeyBinding::new("tab", Indent, Some(CONTEXT)),
        KeyBinding::new("shift-tab", Outdent, Some(CONTEXT)),
        KeyBinding::new("ctrl-v", Paste, Some(CONTEXT)),
        KeyBinding::new("shift-insert", Paste, Some(CONTEXT)),
        KeyBinding::new("ctrl-c", Copy, Some(CONTEXT)),
        KeyBinding::new("ctrl-insert", Copy, Some(CONTEXT)),
        KeyBinding::new("ctrl-x", Cut, Some(CONTEXT)),
        KeyBinding::new("ctrl-z", Undo, Some(CONTEXT)),
        KeyBinding::new("ctrl-y", Redo, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-z", Redo, Some(CONTEXT)),
    ]);
    commands::bind_keys(cx);
}

/// The text changed (typed, pasted, undone...).
pub struct EditorChanged;

/// What an edit did, to group keystrokes for undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Typing,
    Deleting,
    /// Paste, cut, new line, indentation...: undone on its own.
    Other,
}

#[derive(Debug, Clone)]
struct Snapshot {
    content: String,
    selection: Range<usize>,
}

pub struct NoteEditor {
    focus_handle: FocusHandle,
    content: String,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    /// Horizontal position kept while moving up and down.
    goal_x: Option<Pixels>,
    /// Bumped at every change of the text.
    version: u64,
    layout: Option<Layout>,
    last_bounds: Option<Bounds<Pixels>>,
    scroll_y: Pixels,
    /// Scroll to the cursor at the next paint (it moved or the text changed).
    autoscroll: bool,
    is_selecting: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The last edit, to group the next one with it for undo.
    last_edit: Option<(EditKind, Instant)>,
}

impl EventEmitter<EditorChanged> for NoteEditor {}

impl Focusable for NoteEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Every line break becomes `\n`; tabs become spaces.
fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', INDENT)
}

/// Byte ranges of the lines of `text`, without their `\n`.
fn line_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (i, _) in text.match_indices('\n') {
        ranges.push(start..i);
        start = i + 1;
    }
    ranges.push(start..text.len());
    ranges
}

/// The start of the word before `offset` (skipping spaces), like Ctrl+←.
fn word_start_before(text: &str, offset: usize) -> usize {
    text[..offset]
        .split_word_bound_indices()
        .rev()
        .find(|(_, word)| !word.trim().is_empty())
        .map_or(0, |(i, _)| i)
}

/// The end of the word after `offset` (skipping spaces), like Ctrl+→.
fn word_end_after(text: &str, offset: usize) -> usize {
    text[offset..]
        .split_word_bound_indices()
        .find(|(_, word)| !word.trim().is_empty())
        .map_or(text.len(), |(i, word)| offset + i + word.len())
}

impl NoteEditor {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<'_, Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: String::new(),
            placeholder: placeholder.into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            goal_x: None,
            version: 0,
            layout: None,
            last_bounds: None,
            scroll_y: px(0.),
            autoscroll: true,
            is_selecting: false,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
        }
    }

    /// Replaces the text (another note was opened), with the cursor at
    /// its end and no history.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<'_, Self>) {
        self.content = normalize(text);
        let end = self.content.len();
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range = None;
        self.goal_x = None;
        self.scroll_y = px(0.);
        self.autoscroll = true;
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.version += 1;
        cx.notify();
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    /// The layout, if it still matches the text.
    fn current_layout(&self) -> Option<&Layout> {
        self.layout.as_ref().filter(|l| l.version == self.version)
    }

    fn line_of(&self, offset: usize) -> Range<usize> {
        line_ranges(&self.content)
            .into_iter()
            .find(|r| offset <= r.end)
            .unwrap_or(0..0)
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<'_, Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.after_move(window, cx);
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<'_, Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset;
        } else {
            self.selected_range.end = offset;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.after_move(window, cx);
    }

    fn after_move(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        self.autoscroll = true;
        // The next keystroke starts a new undo step.
        self.last_edit = None;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    /// The offset `rows` rows above (negative) or below the cursor,
    /// keeping the horizontal position.
    fn vertical_target(&mut self, rows: isize) -> usize {
        let cursor = self.cursor_offset();
        let Some(layout) = self.current_layout() else {
            return cursor;
        };
        let goal = self.goal_x.unwrap_or_else(|| layout.point_for(cursor).x);
        let target = layout.offset_rows_away(cursor, rows, goal);
        self.goal_x = Some(goal);
        target.unwrap_or(if rows < 0 { 0 } else { self.content.len() })
    }

    fn page_rows(&self) -> isize {
        let height = self.last_bounds.map_or(px(200.), |b| b.size.height);
        #[allow(clippy::cast_possible_truncation, reason = "a few dozen rows")]
        let rows = (height / px(LINE_HEIGHT)).floor() as isize - 1;
        rows.max(1)
    }

    /// Home goes to the start of the row; on the first row of a line,
    /// first to its first character that is not a space.
    fn home_target(&self) -> usize {
        let cursor = self.cursor_offset();
        let line = self.line_of(cursor);
        let row_start = self
            .current_layout()
            .and_then(|l| l.row_bounds(cursor))
            .map_or(line.start, |(start, _)| start);
        if row_start != line.start {
            return row_start;
        }
        let text = &self.content[line.clone()];
        let first = line.start + (text.len() - text.trim_start().len());
        if cursor == first { line.start } else { first }
    }

    fn end_target(&self) -> usize {
        let cursor = self.cursor_offset();
        self.current_layout()
            .and_then(|l| l.row_bounds(cursor))
            .map_or_else(|| self.line_of(cursor).end, |(_, last)| last)
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx);
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx);
        }
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        let target = word_start_before(&self.content, self.cursor_offset());
        self.move_to(target, window, cx);
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        let target = word_end_after(&self.content, self.cursor_offset());
        self.move_to(target, window, cx);
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = self.vertical_target(-1);
        self.move_to(target, window, cx);
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = self.vertical_target(1);
        self.move_to(target, window, cx);
    }

    fn page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = self.vertical_target(-self.page_rows());
        self.move_to(target, window, cx);
    }

    fn page_down(&mut self, _: &PageDown, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = self.vertical_target(self.page_rows());
        self.move_to(target, window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.goal_x = None;
        let target = word_start_before(&self.content, self.cursor_offset());
        self.select_to(target, window, cx);
    }

    fn select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.goal_x = None;
        let target = word_end_after(&self.content, self.cursor_offset());
        self.select_to(target, window, cx);
    }

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = self.vertical_target(-1);
        self.select_to(target, window, cx);
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = self.vertical_target(1);
        self.select_to(target, window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        self.move_to(self.home_target(), window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        self.move_to(self.end_target(), window, cx);
    }

    fn select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        self.select_to(self.home_target(), window, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        self.select_to(self.end_target(), window, cx);
    }

    fn document_start(
        &mut self,
        _: &DocumentStart,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.goal_x = None;
        self.move_to(0, window, cx);
    }

    fn document_end(&mut self, _: &DocumentEnd, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        self.move_to(self.content.len(), window, cx);
    }

    fn select_document_start(
        &mut self,
        _: &SelectDocumentStart,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.goal_x = None;
        self.select_to(0, window, cx);
    }

    fn select_document_end(
        &mut self,
        _: &SelectDocumentEnd,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.goal_x = None;
        self.select_to(self.content.len(), window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.markdown_backspace(window, cx) {
            return;
        }
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                return;
            }
            self.selected_range = prev..self.cursor_offset();
        }
        self.edit(None, "", EditKind::Deleting, window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                return;
            }
            self.selected_range = self.cursor_offset()..next;
        }
        self.edit(None, "", EditKind::Deleting, window, cx);
    }

    fn delete_word_left(
        &mut self,
        _: &DeleteWordLeft,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            let start = word_start_before(&self.content, cursor);
            if start == cursor {
                return;
            }
            self.selected_range = start..cursor;
        }
        self.edit(None, "", EditKind::Other, window, cx);
    }

    fn delete_word_right(
        &mut self,
        _: &DeleteWordRight,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            let end = word_end_after(&self.content, cursor);
            if end == cursor {
                return;
            }
            self.selected_range = cursor..end;
        }
        self.edit(None, "", EditKind::Other, window, cx);
    }

    /// A new line with the indentation of the current one.
    fn newline(&mut self, _: &Newline, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.markdown_newline(window, cx) {
            return;
        }
        let line = self.line_of(self.selected_range.start);
        let before = &self.content[line.start..self.selected_range.start];
        let indent: String = before.chars().take_while(|c| *c == ' ').collect();
        self.edit(None, &format!("\n{indent}"), EditKind::Other, window, cx);
    }

    /// The lines touched by the selection: their start offsets.
    fn selected_line_starts(&self) -> Vec<usize> {
        let range = &self.selected_range;
        line_ranges(&self.content)
            .into_iter()
            .filter(|line| {
                line.end >= range.start
                    && (line.start < range.end || line.start == range.start || range.is_empty())
                    && line.start <= range.end
            })
            .map(|line| line.start)
            .collect()
    }

    /// Tab inserts spaces; with lines selected, it indents them.
    fn indent(&mut self, _: &Indent, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.markdown_indent(window, cx) {
            return;
        }
        let multi_line = self.content[self.selected_range.clone()].contains('\n');
        if !multi_line {
            self.edit(None, INDENT, EditKind::Other, window, cx);
            return;
        }
        let starts = self.selected_line_starts();
        self.push_undo(EditKind::Other);
        let (mut start, mut end) = (self.selected_range.start, self.selected_range.end);
        for &line in starts.iter().rev() {
            self.content.insert_str(line, INDENT);
            if line <= start {
                start += INDENT.len();
            }
            end += INDENT.len();
        }
        let first = starts.first().copied().unwrap_or(0);
        self.selected_range = first.min(start)..end;
        self.after_structure_change();
        self.changed(window, cx);
    }

    /// Shift+Tab takes up to one indentation off the selected lines.
    fn outdent(&mut self, _: &Outdent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let starts = self.selected_line_starts();
        let removable: Vec<(usize, usize)> = starts
            .iter()
            .map(|&line| {
                let spaces = self.content[line..]
                    .bytes()
                    .take(INDENT.len())
                    .take_while(|b| *b == b' ')
                    .count();
                (line, spaces)
            })
            .filter(|(_, spaces)| *spaces > 0)
            .collect();
        if removable.is_empty() {
            return;
        }
        self.push_undo(EditKind::Other);
        let (mut start, mut end) = (self.selected_range.start, self.selected_range.end);
        for &(line, spaces) in removable.iter().rev() {
            self.content.replace_range(line..line + spaces, "");
            let shift = |offset: usize| {
                if offset >= line + spaces {
                    offset - spaces
                } else {
                    offset.min(line)
                }
            };
            start = shift(start);
            end = shift(end);
        }
        self.selected_range = start..end;
        self.after_structure_change();
        self.changed(window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.edit(None, &text, EditKind::Other, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.edit(None, "", EditKind::Other, window, cx);
        }
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(snapshot) = self.undo.pop() else {
            return;
        };
        self.redo.push(self.snapshot());
        self.restore(snapshot, window, cx);
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(snapshot) = self.redo.pop() else {
            return;
        };
        self.undo.push(self.snapshot());
        self.restore(snapshot, window, cx);
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            content: self.content.clone(),
            selection: self.selected_range.clone(),
        }
    }

    fn restore(&mut self, snapshot: Snapshot, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.content = snapshot.content;
        let len = self.content.len();
        self.selected_range = snapshot.selection.start.min(len)..snapshot.selection.end.min(len);
        self.selection_reversed = false;
        self.marked_range = None;
        self.last_edit = None;
        self.changed(window, cx);
    }

    /// Saves the state before an edit of `kind`, unless it continues the
    /// previous one (typing or deleting without a pause).
    fn push_undo(&mut self, kind: EditKind) {
        let now = Instant::now();
        let continues = kind != EditKind::Other
            && self
                .last_edit
                .is_some_and(|(last, at)| last == kind && now - at < UNDO_GROUP);
        if !continues {
            self.undo.push(self.snapshot());
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last_edit = (kind != EditKind::Other).then_some((kind, now));
    }

    /// Replaces `range` (the IME composition or the selection when `None`)
    /// by `text`, leaving the cursor after it.
    fn edit(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        kind: EditKind,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let range = range
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let text = normalize(text);
        if range.is_empty() && text.is_empty() {
            return;
        }
        let structural = text.contains('\n') || self.content[range.clone()].contains('\n');
        self.push_undo(kind);
        self.content.replace_range(range.clone(), &text);
        let cursor = range.start + text.len();
        self.selected_range = cursor..cursor;
        self.selection_reversed = false;
        self.marked_range = None;
        if structural {
            self.after_structure_change();
        }
        self.changed(window, cx);
    }

    /// After any change of the text.
    fn changed(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.version += 1;
        self.goal_x = None;
        self.autoscroll = true;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(EditorChanged);
        cx.notify();
    }

    fn index_for_position(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(layout)) = (self.last_bounds, self.layout.as_ref()) else {
            return 0;
        };
        let local = point(
            position.x - bounds.left(),
            position.y - bounds.top() + self.scroll_y,
        );
        layout.offset_for(local).min(self.content.len())
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        self.goal_x = None;
        if event.click_count == 1 && self.markdown_click(event, window, cx) {
            return;
        }
        let offset = self.index_for_position(event.position);
        if event.click_count >= 3 {
            let line = self.line_of(offset);
            self.selected_range = line;
            self.selection_reversed = false;
            self.after_move(window, cx);
            return;
        }
        if event.click_count == 2 {
            let start = word_start_before(&self.content, self.next_boundary(offset));
            let end = word_end_after(&self.content, start);
            self.selected_range = start..end.max(start);
            self.selection_reversed = false;
            self.after_move(window, cx);
            return;
        }
        self.is_selecting = true;
        if event.modifiers.shift {
            self.select_to(offset, window, cx);
        } else {
            self.move_to(offset, window, cx);
        }
    }

    /// The text-relative point of a window position.
    fn local_point(&self, position: Point<Pixels>) -> Option<Point<Pixels>> {
        let bounds = self.last_bounds?;
        Some(point(
            position.x - bounds.left(),
            position.y - bounds.top() + self.scroll_y,
        ))
    }

    /// A click on a task box ticks it; Ctrl+click on a link opens it.
    fn markdown_click(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let (Some(local), Some(layout)) = (self.local_point(event.position), self.layout.as_ref())
        else {
            return false;
        };
        if let Some(line_start) = layout.task_box_at(local) {
            self.toggle_task_at(line_start, window, cx);
            return true;
        }
        if event.modifiers.control
            && let Some((paragraph, index)) = layout.line_index_at(local)
            && let Some((_, url)) = paragraph.links.iter().find(|(r, _)| r.contains(&index))
        {
            let url = url.trim();
            let url = if url.contains("://") || url.starts_with("mailto:") {
                url.to_owned()
            } else {
                format!("https://{url}")
            };
            crate::state::execute(lumen_core::Action::OpenUrl(url), cx);
            return true;
        }
        false
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<'_, Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.is_selecting {
            self.select_to(self.index_for_position(event.position), window, cx);
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let delta = event.delta.pixel_delta(px(LINE_HEIGHT));
        self.scroll_y -= delta.y;
        self.clamp_scroll();
        cx.stop_propagation();
        cx.notify();
    }

    fn max_scroll(&self) -> Pixels {
        let (Some(bounds), Some(layout)) = (self.last_bounds, self.layout.as_ref()) else {
            return px(0.);
        };
        (layout.height() + px(BOTTOM_MARGIN) - bounds.size.height).max(px(0.))
    }

    fn clamp_scroll(&mut self) {
        self.scroll_y = self.scroll_y.clamp(px(0.), self.max_scroll());
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }
}

impl EntityInputHandler for NoteEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<'_, Self>) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let range = range_utf16.as_ref().map(|r| self.range_from_utf16(r));
        let kind = if new_text.contains('\n') || new_text.chars().count() > 1 {
            EditKind::Other
        } else {
            EditKind::Typing
        };
        self.edit(range, new_text, kind, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let new_text = normalize(new_text);
        self.push_undo(EditKind::Typing);
        self.content.replace_range(range.clone(), &new_text);
        self.marked_range =
            (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_len_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16.map_or_else(
            || range.start + new_text.len()..range.start + new_text.len(),
            |selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_len_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_len_utf16)),
                )
            },
        );
        self.selection_reversed = false;
        self.changed(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let layout = self.layout.as_ref()?;
        let origin = bounds.origin - point(px(0.), self.scroll_y);
        let start = layout.point_for(range.start);
        let end = layout.point_for(range.end);
        Some(Bounds::from_corners(
            origin + start,
            origin + point(end.x.max(start.x), start.y + px(LINE_HEIGHT)),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<usize> {
        Some(self.offset_to_utf16(self.index_for_position(point)))
    }
}

struct EditorElement {
    editor: Entity<NoteEditor>,
}

struct PrepaintState {
    layout: Option<Layout>,
    placeholder: Option<WrappedLine>,
    cursor: Option<PaintQuad>,
    selections: Vec<PaintQuad>,
    scroll_y: Pixels,
    glyphs: Glyphs,
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let editor = self.editor.read(cx);
        // Room for the cursor at the end of the longest row.
        let width = (bounds.size.width - px(NEWLINE_WIDTH)).max(px(40.));
        let layout = layout::lay_out(editor, width, window);
        let placeholder = editor.content.is_empty().then(|| {
            let style = window.text_style();
            let font_size = style.font_size.to_pixels(window.rem_size());
            let text = editor.placeholder.clone();
            let runs = [TextRun {
                len: text.len(),
                font: style.font(),
                color: theme::muted().into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            }];
            window
                .text_system()
                .shape_text(text, font_size, &runs, Some(width), None)
                .ok()
                .and_then(|lines| lines.into_iter().next())
                .unwrap_or_default()
        });

        // Keep the cursor visible.
        let (cursor_at, line_height) = layout.caret(editor.cursor_offset());
        let mut scroll_y = editor.scroll_y;
        let height = bounds.size.height;
        if editor.autoscroll {
            if cursor_at.y < scroll_y {
                scroll_y = cursor_at.y;
            } else if cursor_at.y + line_height > scroll_y + height {
                scroll_y = cursor_at.y + line_height - height;
            }
        }
        let max_scroll = (layout.height() + px(BOTTOM_MARGIN) - height).max(px(0.));
        scroll_y = scroll_y.clamp(px(0.), max_scroll.max(cursor_at.y + line_height - height));
        let origin = bounds.origin - point(px(0.), scroll_y);

        let selected = editor.selected_range.clone();
        let (cursor, selections) = if selected.is_empty() {
            let cursor = fill(
                Bounds::new(origin + cursor_at, size(px(2.), line_height)),
                theme::accent(),
            );
            (Some(cursor), Vec::new())
        } else {
            (
                None,
                layout::selection_quads(&layout, &selected, origin, scroll_y, height),
            )
        };
        self.editor.update(cx, |editor, _| {
            editor.scroll_y = scroll_y;
            editor.autoscroll = false;
        });
        PrepaintState {
            layout: Some(layout),
            placeholder,
            cursor,
            selections,
            scroll_y,
            glyphs: Glyphs::new(window),
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.editor.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        let line_height = px(LINE_HEIGHT);
        let scroll_y = prepaint.scroll_y;
        let origin = bounds.origin - point(px(0.), scroll_y);
        let visible = scroll_y..scroll_y + bounds.size.height;
        let layout = prepaint.layout.take();
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            if let Some(layout) = &layout {
                layout::paint_backgrounds(layout, origin, visible.clone(), window);
            }
            for selection in prepaint.selections.drain(..) {
                window.paint_quad(selection);
            }
            if let Some(placeholder) = &prepaint.placeholder
                && let Err(err) = placeholder.paint(
                    bounds.origin,
                    line_height,
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                )
            {
                log::error!("cannot paint the note placeholder: {err:#}");
            }
            if let Some(layout) = &layout {
                for paragraph in &layout.paragraphs {
                    let top = paragraph.top;
                    if top + paragraph.height() < visible.start || top > visible.end {
                        continue;
                    }
                    if let Err(err) = paragraph.line.paint(
                        origin + point(px(0.), top),
                        paragraph.line_height,
                        gpui::TextAlign::Left,
                        None,
                        window,
                        cx,
                    ) {
                        log::error!("cannot paint a note: {err:#}");
                    }
                }
                layout::paint_decorations(layout, &prepaint.glyphs, origin, visible, window, cx);
            }
            if focus_handle.is_focused(window)
                && let Some(cursor) = prepaint.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        self.editor.update(cx, |editor, _| {
            editor.layout = layout;
            editor.last_bounds = Some(bounds);
        });
    }
}

impl Render for NoteEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::document_start))
            .on_action(cx.listener(Self::document_end))
            .on_action(cx.listener(Self::select_document_start))
            .on_action(cx.listener(Self::select_document_end))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::indent))
            .on_action(cx.listener(Self::outdent))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .map(|element| Self::markdown_listeners(element, cx))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .font_family(theme::FONT_FAMILY)
            .line_height(px(LINE_HEIGHT))
            .text_size(px(TEXT_SIZE))
            .text_color(theme::text())
            .child(EditorElement {
                editor: cx.entity(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_normalization() {
        assert_eq!(line_ranges(""), vec![0..0]);
        assert_eq!(line_ranges("ab\n\ncd"), vec![0..2, 3..3, 4..6]);
        assert_eq!(normalize("a\r\n\tb\rc"), "a\n    b\nc");
    }

    #[test]
    fn word_moves() {
        let text = "ciao mondo,  bello";
        assert_eq!(word_start_before(text, text.len()), 13);
        assert_eq!(word_start_before(text, 13), 10);
        assert_eq!(word_start_before(text, 5), 0);
        assert_eq!(word_end_after(text, 0), 4);
        assert_eq!(word_end_after(text, 4), 10);
        assert_eq!(word_end_after(text, 10), 11);
        assert_eq!(word_end_after(text, text.len()), text.len());
    }
}
