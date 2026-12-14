//! The dictionary panel (`definisci casa`), laid out like Spotlight's: the
//! word and its pronunciation, its senses by part of speech, its origin.
//! Enter opens the page on Wiktionary and Ctrl+Enter copies the senses
//! (the row's actions); the panel itself has no buttons.

use std::ops::Range;
use std::time::Duration;

use gpui::{
    AnimationExt as _, AnyElement, App, Context, HighlightStyle, SharedString, StyledText, div,
    prelude::*, px,
};
use lumen_core::dictionary::{self, Definition, Entry, Lookup, RichText};
use lumen_core::i18n;

use super::{Launcher, Measure, WIKI_CONTENT_WIDTH, WIKI_PADDING, fade_in};
use crate::state::AppState;
use crate::ui::theme;

/// Pause in typing before Wiktionary is asked (`definisci ca`, `cas`…).
const DICTIONARY_DEBOUNCE: Duration = Duration::from_millis(450);
/// Senses shown at most, over all the parts of speech.
const MAX_SENSES: usize = 6;
const PADDING: f32 = WIKI_PADDING + 4.;
const WORD_SIZE: f32 = 29.;
const POS_SIZE: f32 = 17.;
const TEXT_SIZE: f32 = 14.5;
const TEXT_LINE: f32 = 20.;
/// Lines of one sense, and of the origin, at most.
const SENSE_LINES: usize = 5;
const ORIGIN_LINES: usize = 8;
/// Indent of the senses and the origin, and where the bullets hang in it.
const INDENT: f32 = 24.;
const BULLET_OFFSET: f32 = 14.;
const SENSE_GAP: f32 = 14.;
/// Width of the indented text, a little narrower than the column so
/// that the italics, measured as upright, never need a line more.
const TEXT_WIDTH: f32 = WIKI_CONTENT_WIDTH - 8. - INDENT - 6.;
/// Height of a part of speech after the first one.
const POS_HEIGHT: f32 = 44.;
/// The origin's heading and its rule, and its lines kept in view.
const ORIGIN_HEADER: f32 = 54.;
const ORIGIN_MIN_LINES: usize = 3;
/// Room for the senses: the panel at its usual height without the word,
/// the first part of speech, the margins and the credit.
const BODY_HEIGHT: f32 = theme::WIKI_MIN_HEIGHT - 18. - 36. - 36. - 12. - 26.;

impl Launcher {
    /// Reads the definitions of the word asked for, downloading them on a
    /// background thread (after a short pause in typing) when missing or
    /// old; the results are refreshed when they arrive.
    pub(super) fn update_dictionary(&mut self, cx: &mut Context<'_, Self>) {
        let state = cx.global::<AppState>();
        let Some(word) = state.engine.dictionary_word(&self.query) else {
            self.dictionary = None;
            return;
        };
        let (lookup, needs_fetch) = state.dictionary.lookup(&word);
        let loading = self.dictionary_loading.as_deref() == Some(word.as_str());
        if needs_fetch && !loading {
            let service = state.dictionary.clone();
            let http = state.http.clone();
            let wanted = word.clone();
            self.dictionary_loading = Some(word.clone());
            // Open the connection during the pause in typing.
            let (warm_service, warm_http) = (service.clone(), http.clone());
            cx.background_executor()
                .spawn(async move { warm_service.warm_up(warm_http.as_ref()) })
                .detach();
            self.dictionary_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(DICTIONARY_DEBOUNCE).await;
                let still_wanted = this
                    .update(cx, |this, _| {
                        this.dictionary.as_ref().is_some_and(|(w, _)| *w == wanted)
                    })
                    .unwrap_or(false);
                if still_wanted {
                    let word = wanted.clone();
                    cx.background_executor()
                        .spawn(async move { service.fetch(http.as_ref(), &word) })
                        .await;
                }
                let _ = this.update(cx, |this, cx| {
                    this.dictionary_task = None;
                    this.dictionary_loading = None;
                    if still_wanted {
                        this.refresh(cx);
                    }
                });
            }));
        }
        self.dictionary = Some((word, lookup));
    }

    pub(super) fn render_dictionary(word: &str, lookup: &Lookup, cx: &App) -> AnyElement {
        let t = dictionary::text();
        let panel = div()
            .w(px(theme::DETAIL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme::divider())
            .flex()
            .flex_col();
        let (glyph, title, detail, state) = match lookup {
            Lookup::Ready(definition) => {
                return panel
                    .child(Self::render_definition(definition, cx).with_animation(
                        SharedString::from(format!("dictionary:{}", definition.url)),
                        fade_in(),
                        Styled::opacity,
                    ))
                    .into_any_element();
            }
            Lookup::Pending => ("📘", word.to_owned(), t.loading.to_owned(), "pending"),
            Lookup::NotFound => (
                "🔎",
                t.not_found.to_owned(),
                i18n::fill(t.no_definition, word),
                "not-found",
            ),
            Lookup::Failed(error) => ("⚠️", t.unavailable.to_owned(), error.clone(), "failed"),
        };
        let message = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .px_6()
            .child(div().text_size(px(48.)).child(glyph))
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_center()
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .text_center()
                    .line_clamp(3)
                    .child(detail),
            )
            .with_animation(
                SharedString::from(format!("dictionary:{state}:{word}")),
                fade_in(),
                Styled::opacity,
            );
        panel.child(message).into_any_element()
    }

    /// Laid out like Spotlight: the word and its pronunciation, then for
    /// each part of speech its senses (the example after the definition, in
    /// italics), the origin of the word, and the credit to the source.
    ///
    /// The senses that fit above the origin are shown, at least one; the
    /// rest of the panel scrolls.
    fn render_definition(definition: &Definition, cx: &App) -> gpui::Div {
        let t = dictionary::text();
        let mut measure = Measure::sized(cx, TEXT_SIZE);
        #[allow(clippy::cast_precision_loss, reason = "a few lines")]
        let mut height = |text: &str, max: usize| {
            measure.lines(text, TEXT_WIDTH).clamp(1, max) as f32 * TEXT_LINE
        };
        let origin_height = definition.etymology.as_ref().map_or(0., |origin| {
            ORIGIN_HEADER + height(&origin.text, ORIGIN_MIN_LINES)
        });
        let mut room = BODY_HEIGHT - origin_height;
        let mut body: Vec<AnyElement> = Vec::new();
        let mut shown = 0;
        'entries: for entry in &definition.entries {
            if shown == MAX_SENSES {
                break;
            }
            let pos = part_of_speech(entry, body.is_empty() && definition.in_english);
            let has_pos = !pos.is_empty();
            if has_pos {
                if shown > 0 {
                    if room < POS_HEIGHT + TEXT_LINE {
                        break;
                    }
                    room -= POS_HEIGHT;
                }
                body.push(
                    div()
                        .flex_none()
                        .pt(px(if body.is_empty() { 6. } else { 14. }))
                        .pb(px(8.))
                        .text_size(px(POS_SIZE))
                        .line_height(px(22.))
                        .child(pos)
                        .into_any_element(),
                );
            }
            let mut senses = div()
                .flex_none()
                .pl(px(INDENT))
                .flex()
                .flex_col()
                .gap(px(SENSE_GAP));
            for (i, sense) in entry.senses.iter().enumerate() {
                let (text, example) = sense_text(&sense.definition, sense.example.as_deref());
                let needed = height(&text, SENSE_LINES) + SENSE_GAP;
                if shown == MAX_SENSES || (shown > 0 && needed > room) {
                    if i > 0 {
                        body.push(senses.into_any_element());
                    } else if has_pos {
                        // A part of speech without its senses.
                        body.pop();
                    }
                    break 'entries;
                }
                room -= needed;
                shown += 1;
                senses = senses.child(render_sense(i > 0, text, example));
            }
            body.push(senses.into_any_element());
        }
        if let Some(origin) = &definition.etymology {
            body.push(render_origin(t.origin, origin));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id(SharedString::from(format!(
                        "dictionary-body:{}",
                        definition.url
                    )))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(PADDING))
                    .pt(px(18.))
                    .pb(px(12.))
                    .flex()
                    .flex_col()
                    .child(headword(definition))
                    .children(body),
            )
            .child(
                div()
                    .flex_none()
                    .px(px(PADDING))
                    .pb(px(8.))
                    .pt(px(4.))
                    .text_size(px(10.))
                    .text_color(theme::muted())
                    .child(t.attribution(definition.source)),
            )
    }
}

/// The part of speech in lower case, as Spotlight writes it; the first
/// says when the senses are in English.
fn part_of_speech(entry: &Entry, in_english: bool) -> String {
    let t = dictionary::text();
    match (entry.part_of_speech.is_empty(), in_english) {
        (false, true) => format!("{} · {}", entry.part_of_speech.to_lowercase(), t.in_english),
        (true, true) => t.in_english.to_owned(),
        (false, false) => entry.part_of_speech.to_lowercase(),
        (true, false) => String::new(),
    }
}

/// The word, large, and its pronunciation between bars on its baseline.
fn headword(definition: &Definition) -> gpui::Div {
    div()
        .w_full()
        .flex_none()
        .flex()
        .items_baseline()
        .gap(px(10.))
        .overflow_hidden()
        .child(
            div()
                .flex_none()
                .text_size(px(WORD_SIZE))
                .line_height(px(36.))
                .child(definition.word.clone()),
        )
        .when_some(definition.pronunciation.clone(), |d, ipa| {
            d.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(POS_SIZE))
                    .text_color(theme::muted())
                    .child(format!("| {ipa} |")),
            )
        })
}

/// One sense: the definition, then ": " and the example in italics, in one
/// paragraph; after the first, a bullet hangs in the indent.
fn render_sense(bullet: bool, text: String, example: Option<Range<usize>>) -> AnyElement {
    let italic = example.map(|range| (range, italic_style()));
    div()
        .relative()
        .w_full()
        .flex_none()
        .text_size(px(TEXT_SIZE))
        .line_height(px(TEXT_LINE))
        .when(bullet, |d| {
            d.child(
                div()
                    .absolute()
                    .left(px(-BULLET_OFFSET))
                    .top_0()
                    .text_color(theme::muted())
                    .child("•"),
            )
        })
        .child(
            div()
                .line_clamp(SENSE_LINES)
                .child(StyledText::new(text).with_highlights(italic)),
        )
        .into_any_element()
}

/// The definition, then ": " and the example; and where the example is.
fn sense_text(definition: &str, example: Option<&str>) -> (String, Option<Range<usize>>) {
    let ends = if example.is_some() {
        &[':', ' ', '.'][..]
    } else {
        &[':', ' '][..]
    };
    let mut text = definition.trim_end_matches(ends).to_owned();
    let range = example.map(|example| {
        text.push_str(": ");
        let start = text.len();
        text.push_str(example);
        start..text.len()
    });
    (text, range)
}

/// "ORIGINE" over a thin rule, then where the word comes from.
fn render_origin(label: &str, origin: &RichText) -> AnyElement {
    let highlights = origin
        .italic
        .iter()
        .map(|r| (r.clone(), italic_style()))
        .chain(origin.bold.iter().map(|r| {
            (
                r.clone(),
                HighlightStyle {
                    font_weight: Some(gpui::FontWeight::SEMIBOLD),
                    ..HighlightStyle::default()
                },
            )
        }))
        .collect::<Vec<_>>();
    div()
        .flex_none()
        .pt(px(22.))
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(12.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::muted())
                .child(label.to_uppercase()),
        )
        .child(
            div()
                .h(px(1.))
                .w_full()
                .mt(px(5.))
                .mb(px(10.))
                .bg(theme::divider()),
        )
        .child(
            div()
                .pl(px(INDENT))
                .text_size(px(TEXT_SIZE))
                .line_height(px(TEXT_LINE))
                .line_clamp(ORIGIN_LINES)
                .child(StyledText::new(origin.text.clone()).with_highlights(sorted(highlights))),
        )
        .into_any_element()
}

/// GPUI wants the highlights in order and not overlapping.
fn sorted(
    mut highlights: Vec<(Range<usize>, HighlightStyle)>,
) -> Vec<(Range<usize>, HighlightStyle)> {
    highlights.sort_by_key(|(r, _)| r.start);
    let mut end = 0;
    highlights.retain(|(r, _)| {
        let keep = r.start >= end;
        if keep {
            end = r.end;
        }
        keep
    });
    highlights
}

fn italic_style() -> HighlightStyle {
    HighlightStyle {
        font_style: Some(gpui::FontStyle::Italic),
        ..HighlightStyle::default()
    }
}
