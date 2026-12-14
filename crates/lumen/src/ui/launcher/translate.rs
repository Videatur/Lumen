//! Translation in the search bar: `traduci in inglese` + <kbd>Tab</kbd>
//! turns the command into a tag ("Rileva lingua → Inglese"), then what is
//! typed is translated after a pause; the row shows the translation and
//! <kbd>Enter</kbd> copies it, the side panel shows both texts.
//! <kbd>Backspace</kbd> on an empty query or <kbd>Esc</kbd> removes the tag.

use std::sync::Arc;
use std::time::Duration;

use gpui::{AnimationExt as _, AnyElement, Context, SharedString, div, prelude::*, px};
use lumen_core::sections::Section;
use lumen_core::translate::{self, Command, Lookup, Request, Translation};
use lumen_core::{Action, ItemKind, SearchItem, i18n};

use super::{Launcher, fade_in, tag, theme};
use crate::state::AppState;

/// Pause in typing before the text is sent: every request counts against
/// the free allowance.
const TRANSLATE_DEBOUNCE: Duration = Duration::from_millis(400);
/// Id of the only row while the tag is set.
const TRANSLATION_ID: &str = "translation";

/// The tag and what is known about the text typed after it.
#[derive(Default)]
pub(super) struct TranslateState {
    /// The tag: the languages.
    pub command: Option<Command>,
    /// The text asked for, and its state.
    lookup: Option<(Request, Lookup)>,
    /// The last translation shown, kept while the next one is on its way
    /// so the row does not blink at every keystroke.
    shown: Option<(String, Arc<Translation>)>,
    /// The request being downloaded.
    loading: Option<Request>,
    task: Option<gpui::Task<()>>,
}

impl Launcher {
    /// <kbd>Tab</kbd> on a command (`traduci in inglese`, also with text
    /// after it): the languages become the tag, the text stays. Returns
    /// whether it did.
    pub(super) fn translate_tab(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if self.translate.command.is_some() || self.is_folder_search() {
            return false;
        }
        let Some(command) = self.typed_command(cx) else {
            return false;
        };
        let text = command.text.clone();
        self.set_translation(Some(command), text, cx);
        true
    }

    /// The command typed in the query, if translation is on.
    fn typed_command(&self, cx: &Context<'_, Self>) -> Option<Command> {
        if !cx.global::<AppState>().config.translate.enabled {
            return None;
        }
        translate::parse_command(&self.query)
    }

    /// Sets or removes the tag; `text` becomes the query.
    fn set_translation(
        &mut self,
        command: Option<Command>,
        text: String,
        cx: &mut Context<'_, Self>,
    ) {
        let placeholder: SharedString = if command.is_some() {
            translate::text().placeholder.into()
        } else {
            i18n::t().placeholder.into()
        };
        let entering = command.is_some();
        self.translate = TranslateState {
            command,
            ..TranslateState::default()
        };
        self.selected = 0;
        if entering {
            // Nothing of the ordinary search is kept under the tag.
            self.date = None;
            self.filter = None;
            self.folder = None;
            self.folder_name = None;
            self.typed_date = None;
            self.weather = None;
            self.wiki = None;
            self.dictionary = None;
            self.flight = None;
            self.stock = None;
        }
        self.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, cx);
            input.set_suffix(None, cx);
            input.set_text_at_end(text.clone(), cx);
        });
        // Setting the same text again does not search: do it here.
        if self.query == text {
            self.set_query(text, cx);
        }
    }

    /// Removes the tag, keeping the text typed.
    pub(super) fn clear_translation(&mut self, cx: &mut Context<'_, Self>) {
        if self.translate.command.is_some() {
            let text = self.query.clone();
            self.set_translation(None, text, cx);
        }
    }

    /// The only row while the tag is set: the translation of the query
    /// (none while nothing is typed).
    pub(super) fn show_translation(&mut self, cx: &mut Context<'_, Self>) {
        let Some(command) = self.translate.command.clone() else {
            return;
        };
        self.fast_items.clear();
        self.file_items.clear();
        self.content_items.clear();
        self.conversion = None;
        self.clocks.clear();
        self.input
            .update(cx, |input, cx| input.set_suffix(None, cx));
        let request = translate::request(&command, &self.query);
        let state = cx.global::<AppState>();
        let (lookup, needs_fetch) = state.translate.lookup(&request);
        if needs_fetch && self.translate.loading.as_ref() != Some(&request) {
            self.fetch_translation(request.clone(), cx);
        }
        if let Lookup::Ready(translation) = &lookup {
            self.translate.shown = Some((request.text.trim().to_owned(), translation.clone()));
        }
        let row = self.translation_row(&command, &request, &lookup);
        self.translate.lookup = Some((request, lookup));
        self.sections = row
            .iter()
            .map(|row| Section {
                title: translate::text().section,
                items: vec![row.clone()],
            })
            .collect();
        self.items = row.into_iter().collect();
        self.selected = 0;
        cx.notify();
    }

    fn translation_row(
        &self,
        command: &Command,
        request: &Request,
        lookup: &Lookup,
    ) -> Option<SearchItem> {
        let t = translate::text();
        if request.text.trim().is_empty() {
            return None;
        }
        let (title, subtitle) = match lookup {
            Lookup::Ready(translation) => (
                translation.text.clone(),
                Self::translation_subtitle(command, translation),
            ),
            Lookup::Pending => match &self.translate.shown {
                // The previous translation, while the new one comes.
                Some((_, shown)) => (shown.text.clone(), t.loading.to_owned()),
                None => (t.loading.to_owned(), command.label()),
            },
            Lookup::LimitReached => (t.unavailable.to_owned(), t.limit.to_owned()),
            Lookup::Failed(error) => (t.unavailable.to_owned(), error.clone()),
        };
        let copied = match lookup {
            Lookup::Ready(translation) => translation.text.clone(),
            _ => String::new(),
        };
        Some(SearchItem {
            id: TRANSLATION_ID.to_owned(),
            title,
            subtitle,
            kind: ItemKind::Translation,
            action: Action::CopyToClipboard(copied),
            secondary_action: None,
            score: 0,
        })
    }

    /// "Italiano → Inglese · Microsoft Translator".
    fn translation_subtitle(command: &Command, translation: &Translation) -> String {
        let languages = match translation.detected {
            Some(detected) => format!(
                "{} → {}",
                detected.display_name(),
                command.target.display_name()
            ),
            None => command.label(),
        };
        format!("{languages} · {}", translation.provider.credit())
    }

    /// Downloads the translation of `request` after the pause in typing,
    /// unless the text changed meanwhile.
    fn fetch_translation(&mut self, request: Request, cx: &mut Context<'_, Self>) {
        let state = cx.global::<AppState>();
        let service = state.translate.clone();
        let http = state.http.clone();
        self.translate.loading = Some(request.clone());
        // Open the connection during the pause in typing.
        let (warm_service, warm_http) = (service.clone(), http.clone());
        cx.background_executor()
            .spawn(async move { warm_service.warm_up(warm_http.as_ref()) })
            .detach();
        self.translate.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TRANSLATE_DEBOUNCE).await;
            let still_wanted = this
                .update(cx, |this, _| {
                    this.translate
                        .lookup
                        .as_ref()
                        .is_some_and(|(r, _)| *r == request)
                })
                .unwrap_or(false);
            if still_wanted {
                let wanted = request.clone();
                cx.background_executor()
                    .spawn(async move { service.fetch(http.as_ref(), &wanted) })
                    .await;
            }
            let _ = this.update(cx, |this, cx| {
                if this.translate.loading.as_ref() == Some(&request) {
                    this.translate.loading = None;
                    this.translate.task = None;
                }
                if still_wanted {
                    this.refresh(cx);
                }
            });
        }));
    }

    /// `traduci in inglese` → `Tab: traduci in inglese` after the text.
    pub(super) fn translate_hint(&self, cx: &Context<'_, Self>) -> Option<SharedString> {
        if self.translate.command.is_some() || self.is_folder_search() {
            return None;
        }
        let command = self.typed_command(cx)?;
        let name = command.target.name_in(i18n::lang());
        Some(i18n::fill(translate::text().hint, name).into())
    }

    /// The tag before the query; clicking it removes it.
    pub(super) fn render_translate_tag(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let command = self.translate.command.as_ref()?;
        Some(
            tag("translate-tag", format!("🌍 {}", command.label()))
                .on_click(cx.listener(|this, _, _, cx| this.clear_translation(cx)))
                .into_any_element(),
        )
    }

    /// The side panel: the text typed, then its translation, then where
    /// it came from.
    pub(super) fn render_translation(&self) -> Option<AnyElement> {
        let command = self.translate.command.as_ref()?;
        let (request, lookup) = self.translate.lookup.as_ref()?;
        let t = translate::text();
        let (translation, faded) = match lookup {
            Lookup::Ready(translation) => (Some(translation.clone()), false),
            Lookup::Pending => (self.translate.shown.as_ref().map(|(_, s)| s.clone()), true),
            Lookup::LimitReached | Lookup::Failed(_) => (None, false),
        };
        let source = translation
            .as_ref()
            .and_then(|tr| tr.detected)
            .map(|l| i18n::fill(t.detected, l.display_name()))
            .or_else(|| command.source.map(translate::Language::display_name))
            .unwrap_or_else(|| t.auto.to_owned());
        let heading = |text: String| {
            div()
                .text_size(px(12.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::muted())
                .child(text)
        };
        let text_size = |text: &str| match text.chars().count() {
            0..=60 => 20.,
            61..=160 => 16.,
            _ => 14.,
        };
        let typed = request.text.trim().to_owned();
        let result: (String, Option<String>) = match (lookup, &translation) {
            (Lookup::LimitReached, _) => (t.unavailable.to_owned(), Some(t.limit.to_owned())),
            (Lookup::Failed(error), _) => (t.unavailable.to_owned(), Some(error.clone())),
            (_, Some(translation)) => (translation.text.clone(), None),
            (_, None) => (t.loading.to_owned(), None),
        };
        let credit = translation.as_ref().map(|tr| tr.provider.credit());
        let target_size = text_size(&result.0);
        let panel = div()
            .id("translation-panel")
            .w(px(theme::DETAIL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme::divider())
            .flex()
            .flex_col()
            .gap_2()
            .px_6()
            .py_5()
            .overflow_y_scroll()
            .child(heading(source))
            .child(
                div()
                    .text_size(px(text_size(&typed)))
                    .text_color(theme::muted())
                    .child(typed.clone()),
            )
            .child(
                div()
                    .w_full()
                    .h(px(1.))
                    .flex_none()
                    .my_2()
                    .bg(theme::divider()),
            )
            .child(heading(command.target.display_name()))
            .child(
                // Dimmed while the next translation comes.
                div().when(faded, |d| d.opacity(0.6)).child(
                    div()
                        .text_size(px(target_size))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(result.0.clone())
                        .with_animation(
                            SharedString::from(format!("translation:{}", result.0)),
                            fade_in(),
                            Styled::opacity,
                        ),
                ),
            )
            .children(result.1.map(|note| {
                div()
                    .pt_2()
                    .text_size(px(12.))
                    .text_color(theme::warning())
                    .child(note)
            }))
            .child(div().flex_1())
            .children(credit.map(|credit| {
                div()
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child(credit)
            }));
        Some(panel.into_any_element())
    }
}
