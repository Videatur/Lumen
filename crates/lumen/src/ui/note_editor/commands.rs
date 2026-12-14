//! The Markdown commands of the note editor: lists that continue on Enter,
//! formatting shortcuts (bold, headings, lists...), task boxes, moving
//! lines, and the numbering of ordered lists, kept right after each
//! structural change.

use std::ops::Range;

use gpui::{App, Context, KeyBinding, Window, actions};
use lumen_core::notes::markdown::{self, Block, BlockFormat};

use super::{CONTEXT, EditKind, INDENT, NoteEditor, line_ranges};

actions!(
    note_editor,
    [
        PlainNewline,
        ToggleTask,
        MoveLineUp,
        MoveLineDown,
        Bold,
        Italic,
        Strikethrough,
        InlineCode,
        Link,
        Heading1,
        Heading2,
        Heading3,
        Paragraph,
        OrderedList,
        BulletList,
        TaskList,
        Quote,
        CodeBlock,
    ]
);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("shift-enter", PlainNewline, Some(CONTEXT)),
        KeyBinding::new("ctrl-enter", ToggleTask, Some(CONTEXT)),
        KeyBinding::new("alt-up", MoveLineUp, Some(CONTEXT)),
        KeyBinding::new("alt-down", MoveLineDown, Some(CONTEXT)),
        KeyBinding::new("ctrl-b", Bold, Some(CONTEXT)),
        KeyBinding::new("ctrl-i", Italic, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-s", Strikethrough, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-x", Strikethrough, Some(CONTEXT)),
        KeyBinding::new("ctrl-e", InlineCode, Some(CONTEXT)),
        KeyBinding::new("ctrl-l", Link, Some(CONTEXT)),
        KeyBinding::new("ctrl-alt-1", Heading1, Some(CONTEXT)),
        KeyBinding::new("ctrl-alt-2", Heading2, Some(CONTEXT)),
        KeyBinding::new("ctrl-alt-3", Heading3, Some(CONTEXT)),
        KeyBinding::new("ctrl-alt-0", Paragraph, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-7", OrderedList, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-8", BulletList, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-9", TaskList, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-b", Quote, Some(CONTEXT)),
        KeyBinding::new("ctrl-alt-c", CodeBlock, Some(CONTEXT)),
    ]);
}

/// Where `offset` (relative to a line) goes when the line's marker changes
/// from `old` to `new`: text after the marker keeps its place in the text.
fn map_in_line(rel: usize, old: &str, new: &str) -> usize {
    let old_start = markdown::recognise(old, false).content_start();
    let new_start = markdown::recognise(new, false).content_start();
    let mapped = if rel >= old_start {
        new_start + (rel - old_start)
    } else {
        rel.min(new_start)
    };
    mapped.min(new.len())
}

/// `offset` after `removed` bytes at `at` were replaced by `inserted`.
fn shift(offset: usize, at: usize, removed: usize, inserted: usize) -> usize {
    if offset >= at + removed {
        offset - removed + inserted
    } else if offset > at {
        at + inserted.min(offset - at)
    } else {
        offset
    }
}

impl NoteEditor {
    /// The indices of the lines the selection touches; they show their
    /// Markdown syntax.
    pub(super) fn active_lines(&self) -> Range<usize> {
        let line_index = |offset: usize| self.content[..offset].matches('\n').count();
        let len = self.content.len();
        line_index(self.selected_range.start.min(len))
            ..line_index(self.selected_range.end.min(len)) + 1
    }

    /// What the cursor's line is (a heading, a list item...), for the
    /// formatting toolbar.
    pub fn current_block(&self) -> Block {
        let (index, _) = self.line_at(self.cursor_offset());
        markdown::lines(&self.content)
            .get(index)
            .map_or(Block::Paragraph, |line| line.block)
    }

    /// The index and range of the line holding `offset`.
    fn line_at(&self, offset: usize) -> (usize, Range<usize>) {
        line_ranges(&self.content)
            .into_iter()
            .enumerate()
            .find(|(_, r)| offset <= r.end)
            .unwrap_or((0, 0..0))
    }

    /// Renumbers the ordered lists, keeping the selection on its text.
    fn renumber(&mut self) {
        let fixes = {
            let texts: Vec<&str> = self.content.split('\n').collect();
            markdown::renumber(&texts)
        };
        if fixes.is_empty() {
            return;
        }
        let ranges = line_ranges(&self.content);
        for &(index, number) in fixes.iter().rev() {
            let line = ranges[index].clone();
            let md = markdown::recognise(&self.content[line.clone()], false);
            let digits_start = line.start + md.marker.start;
            let digits = self.content[digits_start..]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            let number = number.to_string();
            self.content
                .replace_range(digits_start..digits_start + digits, &number);
            let moved = |o| shift(o, digits_start, digits, number.len());
            self.selected_range = moved(self.selected_range.start)..moved(self.selected_range.end);
        }
    }

    /// Replaces `range` by `text`, selects `selection` (in the new text)
    /// and renumbers the lists: one undo step.
    fn apply(
        &mut self,
        range: Range<usize>,
        text: &str,
        selection: Range<usize>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.push_undo(EditKind::Other);
        self.content.replace_range(range, text);
        let len = self.content.len();
        self.selected_range = selection.start.min(len)..selection.end.min(len);
        self.selection_reversed = false;
        self.marked_range = None;
        self.renumber();
        self.changed(window, cx);
    }

    /// Rewrites every selected line with `rewrite`, keeping the selection
    /// on the same text.
    fn rewrite_lines(
        &mut self,
        rewrite: impl Fn(&str) -> String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let (first, first_range) = self.line_at(self.selected_range.start);
        let (last, last_range) = self.line_at(self.selected_range.end);
        let ranges = line_ranges(&self.content);
        let old: Vec<&str> = ranges[first..=last]
            .iter()
            .map(|r| &self.content[r.clone()])
            .collect();
        let new: Vec<String> = old.iter().map(|l| rewrite(l)).collect();
        // Map an offset to the rewritten text.
        let map = |offset: usize| {
            let mut base = first_range.start;
            for (i, range) in ranges[first..=last].iter().enumerate() {
                if offset <= range.end {
                    return base + map_in_line(offset - range.start, old[i], &new[i]);
                }
                base += new[i].len() + 1;
            }
            base
        };
        let selection = map(self.selected_range.start)..map(self.selected_range.end);
        let text = new.join("\n");
        self.apply(
            first_range.start..last_range.end,
            &text,
            selection,
            window,
            cx,
        );
    }

    /// Enter: a list item or a quote continues on the new line; on an
    /// empty item, Enter ends the list instead.
    pub(super) fn markdown_newline(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let start = self.selected_range.start;
        let (index, line) = self.line_at(start);
        let md = markdown::lines(&self.content).swap_remove(index);
        if !(md.block.is_list() || md.block == Block::Quote) {
            return false;
        }
        let text = &self.content[line.clone()];
        let content_start = line.start + md.content_start();
        if start < content_start {
            return false;
        }
        if self.selected_range.is_empty() && text[md.content_start()..].trim().is_empty() {
            // An empty item: leave the list (one level up when nested).
            let replacement = if md.indent >= INDENT.len() && md.block.is_list() {
                let outdented = &text[INDENT.len()..];
                outdented.to_owned()
            } else {
                String::new()
            };
            let cursor = line.start + replacement.len();
            self.apply(line, &replacement, cursor..cursor, window, cx);
            return true;
        }
        let Some(marker) = markdown::continuation(text, &md) else {
            return false;
        };
        let inserted = format!("\n{marker}");
        let cursor = self.selected_range.start + inserted.len();
        self.apply(
            self.selected_range.clone(),
            &inserted,
            cursor..cursor,
            window,
            cx,
        );
        true
    }

    /// Backspace right after a block's marker removes the marker.
    pub(super) fn markdown_backspace(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.selected_range.is_empty() {
            return false;
        }
        let cursor = self.selected_range.start;
        let (index, line) = self.line_at(cursor);
        let md = markdown::lines(&self.content).swap_remove(index);
        let removable = md.block.is_list() || matches!(md.block, Block::Quote | Block::Heading(_));
        if !removable || md.marker.is_empty() || cursor != line.start + md.marker.end {
            return false;
        }
        let marker = line.start + md.marker.start..line.start + md.marker.end;
        let at = marker.start;
        self.apply(marker, "", at..at, window, cx);
        true
    }

    /// Tab on a list item indents the whole item.
    pub(super) fn markdown_indent(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.selected_range.is_empty() {
            return false;
        }
        let (index, line) = self.line_at(self.selected_range.start);
        if !markdown::lines(&self.content)[index].block.is_list() {
            return false;
        }
        let cursor = self.selected_range.start + INDENT.len();
        self.apply(line.start..line.start, INDENT, cursor..cursor, window, cx);
        true
    }

    /// After Shift+Tab and other edits that can break the numbering.
    pub(super) fn after_structure_change(&mut self) {
        self.renumber();
    }

    /// Ticks or unticks the task of the line starting at `line_start`
    /// (a click on its box).
    pub(super) fn toggle_task_at(
        &mut self,
        line_start: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let (_, line) = self.line_at(line_start);
        let old = self.content[line.clone()].to_owned();
        let new = markdown::toggle_task(&old);
        let keep = |o: usize| {
            if line.contains(&o) || o == line.end {
                line.start + map_in_line(o - line.start, &old, &new)
            } else {
                shift(o, line.start, old.len(), new.len())
            }
        };
        let selection = keep(self.selected_range.start)..keep(self.selected_range.end);
        self.apply(line, &new, selection, window, cx);
    }

    fn plain_newline(&mut self, _: &PlainNewline, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.edit(None, "\n", EditKind::Other, window, cx);
    }

    fn toggle_task(&mut self, _: &ToggleTask, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.rewrite_lines(markdown::toggle_task, window, cx);
    }

    /// Alt+↑/↓: the selected lines swap with the line above or below.
    fn move_lines(&mut self, up: bool, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (first, first_range) = self.line_at(self.selected_range.start);
        let (last, last_range) = self.line_at(self.selected_range.end);
        let ranges = line_ranges(&self.content);
        if (up && first == 0) || (!up && last + 1 >= ranges.len()) {
            return;
        }
        let block = self.content[first_range.start..last_range.end].to_owned();
        let (range, text, delta) = if up {
            let above = ranges[first - 1].clone();
            let other = &self.content[above.clone()];
            (
                above.start..last_range.end,
                format!("{block}\n{other}"),
                -((other.len() + 1).cast_signed()),
            )
        } else {
            let below = ranges[last + 1].clone();
            let other = &self.content[below.clone()];
            (
                first_range.start..below.end,
                format!("{other}\n{block}"),
                (other.len() + 1).cast_signed(),
            )
        };
        let moved = |o: usize| o.saturating_add_signed(delta);
        let selection = moved(self.selected_range.start)..moved(self.selected_range.end);
        let reversed = self.selection_reversed;
        self.apply(range, &text, selection, window, cx);
        self.selection_reversed = reversed;
    }

    fn move_line_up(&mut self, _: &MoveLineUp, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.move_lines(true, window, cx);
    }

    fn move_line_down(
        &mut self,
        _: &MoveLineDown,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.move_lines(false, window, cx);
    }

    /// Wraps the selection in `marker` (or unwraps it if it already is);
    /// with nothing selected, puts the cursor between two markers.
    fn wrap(&mut self, open: &str, close: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        let range = self.selected_range.clone();
        let before = range.start >= open.len() && self.content[..range.start].ends_with(open);
        let after = self.content[range.end..].starts_with(close);
        if before && after && open == close {
            // Already wrapped: take the markers off.
            let outer = range.start - open.len()..range.end + close.len();
            let inner = self.content[range.clone()].to_owned();
            let start = outer.start;
            self.apply(outer, &inner, start..start + inner.len(), window, cx);
            return;
        }
        let selected = &self.content[range.clone()];
        if selected.len() >= open.len() + close.len()
            && selected.starts_with(open)
            && selected.ends_with(close)
            && open == close
        {
            let inner = selected[open.len()..selected.len() - close.len()].to_owned();
            let start = range.start;
            self.apply(range, &inner, start..start + inner.len(), window, cx);
            return;
        }
        let text = format!("{open}{selected}{close}");
        let start = range.start + open.len();
        let selection = start..start + selected.len();
        self.apply(range, &text, selection, window, cx);
    }

    fn bold(&mut self, _: &Bold, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.wrap("**", "**", window, cx);
    }

    fn italic(&mut self, _: &Italic, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.wrap("*", "*", window, cx);
    }

    fn strikethrough(
        &mut self,
        _: &Strikethrough,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.wrap("~~", "~~", window, cx);
    }

    fn inline_code(&mut self, _: &InlineCode, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.wrap("`", "`", window, cx);
    }

    /// `[selection](|)`, or `[|]()` with nothing selected.
    fn link(&mut self, _: &Link, window: &mut Window, cx: &mut Context<'_, Self>) {
        let range = self.selected_range.clone();
        let selected = self.content[range.clone()].to_owned();
        let text = format!("[{selected}]()");
        let cursor = if selected.is_empty() {
            range.start + 1
        } else {
            range.start + selected.len() + 3
        };
        self.apply(range, &text, cursor..cursor, window, cx);
    }

    /// Switches the selected lines to `format`; if they all are already,
    /// back to paragraphs.
    fn block_format(
        &mut self,
        format: BlockFormat,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let (first, _) = self.line_at(self.selected_range.start);
        let (last, _) = self.line_at(self.selected_range.end);
        let lines = markdown::lines(&self.content);
        let is = |block: Block| match (format, block) {
            (BlockFormat::Heading(a), Block::Heading(b)) => a == b,
            (BlockFormat::Bullet, Block::Bullet)
            | (BlockFormat::Ordered, Block::Ordered(_))
            | (BlockFormat::Task, Block::Task { .. })
            | (BlockFormat::Quote, Block::Quote) => true,
            (BlockFormat::Paragraph, block) => block == Block::Paragraph,
            _ => false,
        };
        if lines[first..=last]
            .iter()
            .any(|l| matches!(l.block, Block::Code | Block::Fence))
        {
            return;
        }
        let all = lines[first..=last].iter().all(|l| is(l.block));
        self.rewrite_lines(
            |line| {
                let md = markdown::recognise(line, false);
                if is(md.block) && !all {
                    line.to_owned()
                } else if format == BlockFormat::Paragraph
                    || md.block == Block::Paragraph
                    || is(md.block)
                {
                    markdown::reformat(line, format)
                } else {
                    // Another kind of block: replace its marker.
                    let plain = markdown::reformat(line, BlockFormat::Paragraph);
                    markdown::reformat(&plain, format)
                }
            },
            window,
            cx,
        );
    }

    fn heading1(&mut self, _: &Heading1, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.block_format(BlockFormat::Heading(1), window, cx);
    }

    fn heading2(&mut self, _: &Heading2, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.block_format(BlockFormat::Heading(2), window, cx);
    }

    fn heading3(&mut self, _: &Heading3, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.block_format(BlockFormat::Heading(3), window, cx);
    }

    fn paragraph(&mut self, _: &Paragraph, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.block_format(BlockFormat::Paragraph, window, cx);
    }

    fn ordered_list(&mut self, _: &OrderedList, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.block_format(BlockFormat::Ordered, window, cx);
    }

    fn bullet_list(&mut self, _: &BulletList, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.block_format(BlockFormat::Bullet, window, cx);
    }

    fn task_list(&mut self, _: &TaskList, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.block_format(BlockFormat::Task, window, cx);
    }

    fn quote(&mut self, _: &Quote, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.block_format(BlockFormat::Quote, window, cx);
    }

    /// Puts the selected lines between ```` ``` ```` fences (or an empty block at
    /// the cursor); inside a block, takes its fences away.
    fn code_block(&mut self, _: &CodeBlock, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (first, first_range) = self.line_at(self.selected_range.start);
        let (last, last_range) = self.line_at(self.selected_range.end);
        let lines = markdown::lines(&self.content);
        let ranges = line_ranges(&self.content);
        // Inside a code block: find its fences and remove them.
        if matches!(lines[first].block, Block::Code | Block::Fence) {
            let open = (0..=first).rev().find(|&i| {
                lines[i].block == Block::Fence
                    && (i == 0
                        || lines[..i]
                            .iter()
                            .filter(|l| l.block == Block::Fence)
                            .count()
                            % 2
                            == 0)
            });
            if let Some(open) = open
                && let Some(close) =
                    (open + 1..lines.len()).find(|&i| lines[i].block == Block::Fence)
            {
                let inner = if close > open + 1 {
                    self.content[ranges[open + 1].start..ranges[close - 1].end].to_owned()
                } else {
                    String::new()
                };
                let start = ranges[open].start;
                let end = ranges[close].end;
                let cursor = self
                    .selected_range
                    .start
                    .saturating_sub(ranges[open].len() + 1)
                    .max(start);
                self.apply(start..end, &inner, cursor..cursor, window, cx);
            }
            return;
        }
        let empty_line = first == last && self.content[first_range.clone()].trim().is_empty();
        if empty_line {
            let cursor = first_range.start + 4;
            self.apply(first_range, "```\n\n```", cursor..cursor, window, cx);
            return;
        }
        let body = self.content[first_range.start..last_range.end].to_owned();
        let text = format!("```\n{body}\n```");
        let selection = first_range.start + 4..first_range.start + 4 + body.len();
        self.apply(
            first_range.start..last_range.end,
            &text,
            selection,
            window,
            cx,
        );
    }

    /// The listeners of the commands above, on the editor's element.
    pub(super) fn markdown_listeners<E: gpui::InteractiveElement>(
        element: E,
        cx: &mut Context<'_, Self>,
    ) -> E {
        element
            .on_action(cx.listener(Self::plain_newline))
            .on_action(cx.listener(Self::toggle_task))
            .on_action(cx.listener(Self::move_line_up))
            .on_action(cx.listener(Self::move_line_down))
            .on_action(cx.listener(Self::bold))
            .on_action(cx.listener(Self::italic))
            .on_action(cx.listener(Self::strikethrough))
            .on_action(cx.listener(Self::inline_code))
            .on_action(cx.listener(Self::link))
            .on_action(cx.listener(Self::heading1))
            .on_action(cx.listener(Self::heading2))
            .on_action(cx.listener(Self::heading3))
            .on_action(cx.listener(Self::paragraph))
            .on_action(cx.listener(Self::ordered_list))
            .on_action(cx.listener(Self::bullet_list))
            .on_action(cx.listener(Self::task_list))
            .on_action(cx.listener(Self::quote))
            .on_action(cx.listener(Self::code_block))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_follow_marker_changes() {
        assert_eq!(map_in_line(5, "- abc", "- [ ] abc"), 9);
        assert_eq!(map_in_line(2, "- abc", "abc"), 0);
        assert_eq!(map_in_line(0, "abc", "## abc"), 3);
        assert_eq!(map_in_line(3, "abc", "## abc"), 6);
    }

    #[test]
    fn shifting() {
        assert_eq!(shift(10, 2, 3, 1), 8);
        assert_eq!(shift(1, 2, 3, 1), 1);
        assert_eq!(shift(4, 2, 3, 1), 3);
    }
}
