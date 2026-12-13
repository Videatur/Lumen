//! Multi-line text input for the code of a snippet, in a monospace font,
//! with IME support. Built like [`super::text_input`], one shaped line per
//! line of text: Enter starts a new line (keeping the indentation), Tab
//! indents, the view scrolls to keep the cursor visible.
//!
//! Keys it does not take bubble up to the launcher: Ctrl+Enter saves,
//! Shift+Tab goes back to the name, Esc cancels.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, GlobalElementId, KeyBinding, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ScrollEvent,
    ShapedLine, SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window, actions, div,
    fill, point, prelude::*, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation as _;

use super::theme;

actions!(
    code_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectAll,
        Home,
        End,
        SelectHome,
        SelectEnd,
        DocumentStart,
        DocumentEnd,
        PageUp,
        PageDown,
        Newline,
        Indent,
        Paste,
        Cut,
        Copy,
    ]
);

const CONTEXT: &str = "CodeInput";
const TEXT_SIZE: f32 = 13.;
const LINE_HEIGHT: f32 = 19.;
/// What Tab inserts; tabs in pasted text become the same.
const INDENT: &str = "    ";
/// Shown at the end of a selected line, standing for its line break.
const NEWLINE_WIDTH: f32 = 6.;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some(CONTEXT)),
        KeyBinding::new("delete", Delete, Some(CONTEXT)),
        KeyBinding::new("left", Left, Some(CONTEXT)),
        KeyBinding::new("right", Right, Some(CONTEXT)),
        KeyBinding::new("up", Up, Some(CONTEXT)),
        KeyBinding::new("down", Down, Some(CONTEXT)),
        KeyBinding::new("shift-left", SelectLeft, Some(CONTEXT)),
        KeyBinding::new("shift-right", SelectRight, Some(CONTEXT)),
        KeyBinding::new("shift-up", SelectUp, Some(CONTEXT)),
        KeyBinding::new("shift-down", SelectDown, Some(CONTEXT)),
        KeyBinding::new("ctrl-a", SelectAll, Some(CONTEXT)),
        KeyBinding::new("home", Home, Some(CONTEXT)),
        KeyBinding::new("end", End, Some(CONTEXT)),
        KeyBinding::new("shift-home", SelectHome, Some(CONTEXT)),
        KeyBinding::new("shift-end", SelectEnd, Some(CONTEXT)),
        KeyBinding::new("ctrl-home", DocumentStart, Some(CONTEXT)),
        KeyBinding::new("ctrl-end", DocumentEnd, Some(CONTEXT)),
        KeyBinding::new("pageup", PageUp, Some(CONTEXT)),
        KeyBinding::new("pagedown", PageDown, Some(CONTEXT)),
        KeyBinding::new("enter", Newline, Some(CONTEXT)),
        KeyBinding::new("shift-enter", Newline, Some(CONTEXT)),
        KeyBinding::new("tab", Indent, Some(CONTEXT)),
        KeyBinding::new("ctrl-v", Paste, Some(CONTEXT)),
        KeyBinding::new("ctrl-c", Copy, Some(CONTEXT)),
        KeyBinding::new("ctrl-x", Cut, Some(CONTEXT)),
    ]);
}

pub struct CodeInput {
    focus_handle: FocusHandle,
    content: String,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    /// Horizontal position kept while moving up and down.
    goal_x: Option<Pixels>,
    /// The lines as last painted, with the offset each one starts at.
    last_lines: Vec<(usize, ShapedLine)>,
    last_bounds: Option<Bounds<Pixels>>,
    scroll: Point<Pixels>,
    /// Scroll to the cursor at the next paint (it moved or the text changed).
    autoscroll: bool,
    is_selecting: bool,
}

impl Focusable for CodeInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Tabs become spaces and every line break `\n`.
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

impl CodeInput {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<'_, Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: String::new(),
            placeholder: placeholder.into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            goal_x: None,
            last_lines: Vec::new(),
            last_bounds: None,
            scroll: Point::default(),
            autoscroll: true,
            is_selecting: false,
        }
    }

    /// Replaces the text, with the cursor at its start.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<'_, Self>) {
        self.content = normalize(text);
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.scroll = Point::default();
        cx.notify();
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    fn line_of(&self, offset: usize) -> (usize, Range<usize>) {
        let ranges = line_ranges(&self.content);
        let index = ranges
            .iter()
            .position(|r| offset <= r.end)
            .unwrap_or(ranges.len() - 1);
        (index, ranges[index].clone())
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn x_for_offset(&self, offset: usize) -> Pixels {
        let (index, range) = self.line_of(offset);
        self.last_lines
            .get(index)
            .filter(|(start, line)| *start == range.start && line.text.len() == range.len())
            .map_or(px(0.), |(_, line)| line.x_for_index(offset - range.start))
    }

    /// The offset on line `index` closest to `x`.
    fn offset_on_line(&self, index: usize, x: Pixels) -> usize {
        let ranges = line_ranges(&self.content);
        let Some(range) = ranges.get(index) else {
            return self.content.len();
        };
        let column = self
            .last_lines
            .get(index)
            .filter(|(start, line)| *start == range.start && line.text.len() == range.len())
            .map_or(0, |(_, line)| line.closest_index_for_x(x));
        range.start + column.min(range.len())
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

    /// The offset `lines` lines above (negative) or below the cursor,
    /// keeping the horizontal position.
    fn vertical_target(&mut self, lines: isize) -> usize {
        let cursor = self.cursor_offset();
        let (index, _) = self.line_of(cursor);
        let goal = self.goal_x.unwrap_or_else(|| self.x_for_offset(cursor));
        self.goal_x = Some(goal);
        let count = line_ranges(&self.content).len();
        let target = index.cast_signed() + lines;
        if target < 0 {
            0
        } else if target.cast_unsigned() >= count {
            self.content.len()
        } else {
            self.offset_on_line(target.cast_unsigned(), goal)
        }
    }

    fn page_lines(&self) -> isize {
        let height = self.last_bounds.map_or(px(200.), |b| b.size.height);
        #[allow(clippy::cast_possible_truncation, reason = "a few dozen lines")]
        let lines = (height / px(LINE_HEIGHT)).floor() as isize;
        lines.max(1)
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

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = self.vertical_target(-1);
        self.move_to(target, window, cx);
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = self.vertical_target(1);
        self.move_to(target, window, cx);
    }

    fn page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = self.vertical_target(-self.page_lines());
        self.move_to(target, window, cx);
    }

    fn page_down(&mut self, _: &PageDown, window: &mut Window, cx: &mut Context<'_, Self>) {
        let target = self.vertical_target(self.page_lines());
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

    /// Home goes to the first character of the line that is not a space,
    /// or to the line start if already there.
    fn home_target(&self) -> usize {
        let (_, range) = self.line_of(self.cursor_offset());
        let line = &self.content[range.clone()];
        let first = range.start + (line.len() - line.trim_start().len());
        if self.cursor_offset() == first {
            range.start
        } else {
            first
        }
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        self.move_to(self.home_target(), window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        let (_, range) = self.line_of(self.cursor_offset());
        self.move_to(range.end, window, cx);
    }

    fn select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        self.select_to(self.home_target(), window, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.goal_x = None;
        let (_, range) = self.line_of(self.cursor_offset());
        self.select_to(range.end, window, cx);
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

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                return;
            }
            self.select_to(prev, window, cx);
        }
        self.insert("", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                return;
            }
            self.select_to(next, window, cx);
        }
        self.insert("", window, cx);
    }

    /// A new line with the indentation of the current one.
    fn newline(&mut self, _: &Newline, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (_, range) = self.line_of(self.selected_range.start);
        let line = &self.content[range.start..self.selected_range.start];
        let indent: String = line.chars().take_while(|c| *c == ' ').collect();
        self.insert(&format!("\n{indent}"), window, cx);
    }

    fn indent(&mut self, _: &Indent, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.insert(INDENT, window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.insert(&text, window, cx);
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
            self.insert("", window, cx);
        }
    }

    fn insert(&mut self, text: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.replace_text_in_range(None, text, window, cx);
    }

    fn index_for_position(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = self.last_bounds else {
            return 0;
        };
        let y = position.y - bounds.top() + self.scroll.y;
        if y < px(0.) {
            return 0;
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a non-negative line number"
        )]
        let index = (y / px(LINE_HEIGHT)).floor() as usize;
        if index >= line_ranges(&self.content).len() {
            return self.content.len();
        }
        self.offset_on_line(index, position.x - bounds.left() + self.scroll.x)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.is_selecting = true;
        self.goal_x = None;
        window.focus(&self.focus_handle, cx);
        let offset = self.index_for_position(event.position);
        if event.modifiers.shift {
            self.select_to(offset, window, cx);
        } else {
            self.move_to(offset, window, cx);
        }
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
        self.scroll.y -= delta.y;
        self.scroll.x -= delta.x;
        self.clamp_scroll();
        cx.stop_propagation();
        cx.notify();
    }

    fn clamp_scroll(&mut self) {
        let Some(bounds) = self.last_bounds else {
            return;
        };
        #[allow(clippy::cast_precision_loss, reason = "a few thousand lines")]
        let height = px(LINE_HEIGHT * line_ranges(&self.content).len() as f32);
        let max_y = (height - bounds.size.height).max(px(0.));
        let width = self
            .last_lines
            .iter()
            .map(|(_, l)| l.width)
            .fold(px(0.), Pixels::max);
        let max_x = (width + px(NEWLINE_WIDTH) - bounds.size.width).max(px(0.));
        self.scroll.y = self.scroll.y.clamp(px(0.), max_y);
        self.scroll.x = self.scroll.x.clamp(px(0.), max_x);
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

    /// Where `offset` is drawn, relative to the element.
    fn point_for_offset(&self, offset: usize) -> Point<Pixels> {
        let (index, _) = self.line_of(offset);
        #[allow(clippy::cast_precision_loss, reason = "a few thousand lines")]
        let y = px(LINE_HEIGHT * index as f32);
        point(self.x_for_offset(offset), y)
    }
}

impl EntityInputHandler for CodeInput {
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
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let new_text = normalize(new_text);
        self.content.replace_range(range.clone(), &new_text);
        let cursor = range.start + new_text.len();
        self.selected_range = cursor..cursor;
        self.selection_reversed = false;
        self.marked_range = None;
        self.goal_x = None;
        self.autoscroll = true;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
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
        self.autoscroll = true;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let origin = bounds.origin - self.scroll;
        let start = self.point_for_offset(range.start);
        let end = self.point_for_offset(range.end);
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

struct CodeElement {
    input: Entity<CodeInput>,
}

struct PrepaintState {
    lines: Vec<(usize, ShapedLine)>,
    placeholder: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selections: Vec<PaintQuad>,
    scroll: Point<Pixels>,
}

/// Shapes every line of `input`, and the placeholder when it is empty.
fn shape(input: &CodeInput, window: &Window) -> (Vec<(usize, ShapedLine)>, Option<ShapedLine>) {
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let run = |len: usize, color: gpui::Hsla| TextRun {
        len,
        font: style.font(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let content = &input.content;
    let marked = input.marked_range.clone();
    let lines: Vec<(usize, ShapedLine)> = line_ranges(content)
        .into_iter()
        .map(|range| {
            let text = &content[range.clone()];
            let mut runs = vec![run(text.len(), style.color)];
            // Underline the IME composition on its line.
            if let Some(m) = marked
                .as_ref()
                .filter(|m| m.start >= range.start && m.end <= range.end)
            {
                let (before, during) = (m.start - range.start, m.end - m.start);
                runs = [
                    run(before, style.color),
                    TextRun {
                        underline: Some(UnderlineStyle {
                            color: Some(style.color),
                            thickness: px(1.),
                            wavy: false,
                        }),
                        ..run(during, style.color)
                    },
                    run(text.len() - before - during, style.color),
                ]
                .into_iter()
                .filter(|r| r.len > 0)
                .collect();
            }
            let shaped = window.text_system().shape_line(
                SharedString::from(text.to_owned()),
                font_size,
                &runs,
                None,
            );
            (range.start, shaped)
        })
        .collect();
    let placeholder = content.is_empty().then(|| {
        let text = input.placeholder.clone();
        let runs = [run(text.len(), theme::muted().into())];
        window
            .text_system()
            .shape_line(text, font_size, &runs, None)
    });
    (lines, placeholder)
}

impl Element for CodeElement {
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
        let input = self.input.read(cx);
        let content = input.content.clone();
        let (lines, placeholder) = shape(input, window);

        // Line geometry, from the fresh shapes.
        let line_ranges = line_ranges(&content);
        let locate = |offset: usize| -> (usize, Pixels) {
            let index = line_ranges
                .iter()
                .position(|r| offset <= r.end)
                .unwrap_or(line_ranges.len() - 1);
            let x = lines[index]
                .1
                .x_for_index(offset - line_ranges[index].start);
            (index, x)
        };
        let line_height = px(LINE_HEIGHT);
        #[allow(clippy::cast_precision_loss, reason = "a few thousand lines")]
        let top = |index: usize| line_height * index as f32;
        let selected = input.selected_range.clone();
        let (cursor_line, cursor_x) = locate(input.cursor_offset());

        // Keep the cursor visible.
        let mut scroll = input.scroll;
        if input.autoscroll {
            let (y, height, width) = (top(cursor_line), bounds.size.height, bounds.size.width);
            if y < scroll.y {
                scroll.y = y;
            } else if y + line_height > scroll.y + height {
                scroll.y = y + line_height - height;
            }
            let margin = px(24.);
            if cursor_x < scroll.x {
                scroll.x = (cursor_x - margin).max(px(0.));
            } else if cursor_x + px(2.) > scroll.x + width {
                scroll.x = cursor_x + margin - width;
            }
        }
        let origin = bounds.origin - scroll;

        let mut selections = Vec::new();
        let cursor = if selected.is_empty() {
            Some(fill(
                Bounds::new(
                    origin + point(cursor_x, top(cursor_line)),
                    size(px(2.), line_height),
                ),
                theme::accent(),
            ))
        } else {
            let (first, start_x) = locate(selected.start);
            let (last, end_x) = locate(selected.end);
            for (index, (_, line)) in lines.iter().enumerate().take(last + 1).skip(first) {
                let from = if index == first { start_x } else { px(0.) };
                let to = if index == last {
                    end_x
                } else {
                    line.width + px(NEWLINE_WIDTH)
                };
                selections.push(fill(
                    Bounds::from_corners(
                        origin + point(from, top(index)),
                        origin + point(to, top(index) + line_height),
                    ),
                    theme::selected(),
                ));
            }
            None
        };
        self.input.update(cx, |input, _| {
            input.scroll = scroll;
            input.autoscroll = false;
        });
        PrepaintState {
            lines,
            placeholder,
            cursor,
            selections,
            scroll,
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
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let line_height = px(LINE_HEIGHT);
        let origin = bounds.origin - prepaint.scroll;
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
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
                log::error!("cannot paint the code placeholder: {err:#}");
            }
            for (index, (_, line)) in prepaint.lines.iter().enumerate() {
                #[allow(clippy::cast_precision_loss, reason = "a few thousand lines")]
                let y = line_height * index as f32;
                if y + line_height < prepaint.scroll.y || y > prepaint.scroll.y + bounds.size.height
                {
                    continue;
                }
                if let Err(err) = line.paint(
                    origin + point(px(0.), y),
                    line_height,
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                ) {
                    log::error!("cannot paint code: {err:#}");
                }
            }
            if focus_handle.is_focused(window)
                && let Some(cursor) = prepaint.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        let lines = std::mem::take(&mut prepaint.lines);
        self.input.update(cx, |input, _| {
            input.last_lines = lines;
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for CodeInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::document_start))
            .on_action(cx.listener(Self::document_end))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::indent))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .font_family(theme::CODE_FONT_FAMILY)
            .line_height(px(LINE_HEIGHT))
            .text_size(px(TEXT_SIZE))
            .child(CodeElement { input: cx.entity() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_normalization() {
        assert_eq!(line_ranges(""), vec![0..0]);
        assert_eq!(line_ranges("ab\n\ncd"), vec![0..2, 3..3, 4..6]);
        assert_eq!(line_ranges("a\n"), vec![0..1, 2..2]);
        assert_eq!(normalize("a\r\n\tb\rc"), "a\n    b\nc");
    }
}
