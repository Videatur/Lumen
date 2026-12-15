//! The search window: input, sectioned results and footer, or the
//! settings view, or the snippet views.

mod clipboard;
mod dictionary;
mod emoji;
mod flight;
mod gifs;
mod library;
mod maps;
mod quicklinks;
mod settings;
mod snippets;
mod stocks;
mod translate;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, App, ClipboardItem, Context, Entity, FocusHandle, Focusable,
    KeyBinding, MouseButton, ScrollHandle, SharedString, Subscription, Task, Window,
    WindowControlArea, actions, div, ease_out_quint, img, prelude::*, px, size,
};
use lumen_core::color::{COLOR_ID, Color};
use lumen_core::content_search;
use lumen_core::convert::{CONVERSION_ID, Conversion};
use lumen_core::file_date::{self, DateQuery, Period};
use lumen_core::file_filter::{self, FileFilter, Filters, Hidden};
use lumen_core::matcher::{self, Query};
use lumen_core::preview;
use lumen_core::sections::{Section, build_sections};
use lumen_core::weather::{self, Lookup, Weather};
use lumen_core::wiki::{self, Article};
use lumen_core::world_clock::{self, Answer, Place};
use lumen_core::{Action, ItemKind, SearchItem, SystemCommand, i18n};

use super::text_input::{BackspaceAtStart, TextChanged, TextInput};
use super::theme;
use crate::state::{self, AppState};
use crate::{details, icons};

actions!(
    launcher,
    [
        SelectNext,
        SelectPrevious,
        Confirm,
        ConfirmSecondary,
        Dismiss,
        Decrease,
        Increase,
        TabPressed,
        BackTabPressed,
        DeleteItem,
        TogglePin,
        CycleFilter,
        NewItem,
        EditItem
    ]
);

const CONTEXT: &str = "Launcher";
/// Pause in typing before a forecast is downloaded (`meteo ro`, `meteo rom`…).
const WEATHER_DEBOUNCE: Duration = Duration::from_millis(300);
/// Pause in typing before Wikipedia is asked (`wiki dan`, `wiki dant`…):
/// longer than the weather's, since topics are longer than town names.
const WIKI_DEBOUNCE: Duration = Duration::from_millis(450);
/// Largest picture in the Wikipedia panel, in logical pixels.
const WIKI_PICTURE_WIDTH: f32 = 120.;
const WIKI_PICTURE_HEIGHT: f32 = 110.;
const WIKI_PICTURE_GAP: f32 = 12.;
/// Lines of the introduction shown at most, beside and below the picture.
const WIKI_TEXT_LINES: usize = 10;
const WIKI_TEXT_SIZE: f32 = 13.;
const WIKI_LINE_HEIGHT: f32 = 18.;
const WIKI_FACT_HEIGHT: f32 = 23.;
/// Left and right padding of the Wikipedia panel.
const WIKI_PADDING: f32 = 20.;
/// Width of the panel's content: the panel less its left border and
/// padding.
const WIKI_CONTENT_WIDTH: f32 = theme::DETAIL_WIDTH - 1. - 2. * WIKI_PADDING;
/// How long the window takes to grow or shrink to fit the results.
const RESIZE_DURATION: Duration = Duration::from_millis(140);
/// How long a row or header that was not shown before takes to fade in.
const FADE_IN: Duration = Duration::from_millis(120);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, Some(CONTEXT)),
        // Turns the last word into a file-type tag when it is one, or the
        // folder selected by a `/` search into a folder tag, otherwise
        // selects the next result.
        KeyBinding::new("tab", TabPressed, Some(CONTEXT)),
        KeyBinding::new("up", SelectPrevious, Some(CONTEXT)),
        // Selects the previous result; in the settings, switches between
        // the categories and their options like Tab.
        KeyBinding::new("shift-tab", BackTabPressed, Some(CONTEXT)),
        KeyBinding::new("enter", Confirm, Some(CONTEXT)),
        KeyBinding::new("ctrl-enter", ConfirmSecondary, Some(CONTEXT)),
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
        // Only reached in the settings view: the text inputs take the
        // arrows while they have the focus.
        KeyBinding::new("left", Decrease, Some(CONTEXT)),
        KeyBinding::new("right", Increase, Some(CONTEXT)),
        // Only reached in the settings: the text inputs take Del.
        KeyBinding::new("delete", DeleteItem, Some(CONTEXT)),
        // Deletes the selected entry of the clipboard history, note or
        // snippet.
        KeyBinding::new("ctrl-shift-delete", DeleteItem, Some(CONTEXT)),
        // Pin the selected entry of the clipboard history; show one kind.
        KeyBinding::new("ctrl-.", TogglePin, Some(CONTEXT)),
        KeyBinding::new("ctrl-p", CycleFilter, Some(CONTEXT)),
        // The note and snippet lists: write a new one, edit the selected.
        KeyBinding::new("ctrl-n", NewItem, Some(CONTEXT)),
        KeyBinding::new("ctrl-e", EditItem, Some(CONTEXT)),
    ]);
}

pub struct Launcher {
    input: Entity<TextInput>,
    query: String,
    /// File-type tag shown before the query: only such files are searched.
    filter: Option<FileFilter>,
    /// Folder tag shown before the query: only its content is searched.
    folder: Option<PathBuf>,
    /// The name the folder tag shows: the result's title when it was
    /// chosen ("Documenti" for `Documents`), else the path's last part.
    folder_name: Option<String>,
    /// Date tag: only files modified in this period are searched.
    date: Option<Period>,
    /// A date written in the query ("file di ieri"), read at every
    /// keystroke: it filters like the tag, before <kbd>Tab</kbd> makes it one.
    typed_date: Option<DateQuery>,
    /// Results of the synchronous providers for `query`.
    fast_items: Vec<SearchItem>,
    /// Results of the file index for `query`, arriving later.
    file_items: Vec<SearchItem>,
    /// Files found by their contents (Windows Search), after the names.
    content_items: Vec<SearchItem>,
    sections: Vec<Section>,
    /// Unit or currency conversion of `query`, detailed in a side panel.
    conversion: Option<Conversion>,
    /// Place asked for by a weather question, and what is known about it.
    weather: Option<(String, Lookup)>,
    /// Place whose forecast is being downloaded.
    weather_loading: Option<String>,
    weather_task: Option<Task<()>>,
    /// Word asked to the dictionary, and what is known about it.
    dictionary: Option<(String, lumen_core::dictionary::Lookup)>,
    /// Word whose definitions are being downloaded.
    dictionary_loading: Option<String>,
    dictionary_task: Option<Task<()>>,
    /// Topic asked to Wikipedia, and what is known about it.
    wiki: Option<(String, wiki::Lookup)>,
    /// Topic whose article is being downloaded.
    wiki_loading: Option<String>,
    wiki_task: Option<Task<()>>,
    /// Flight number asked for, and what is known about it.
    flight: Option<(lumen_core::flight::FlightCode, lumen_core::flight::Lookup)>,
    /// Flight number being downloaded (IATA form).
    flight_loading: Option<String>,
    flight_task: Option<Task<()>>,
    /// Stock asked for, and what is known about it.
    stock: Option<(lumen_core::stocks::StockQuery, lumen_core::stocks::Lookup)>,
    /// Stock search being downloaded ([`lumen_core::stocks::StockQuery::key`]).
    stock_loading: Option<String>,
    stock_task: Option<Task<()>>,
    /// Places asked for by a world clock question, in row order.
    clocks: Vec<Answer>,
    /// Searches again at every new minute while clocks are shown.
    clock_task: Option<Task<()>>,
    /// `sections` flattened, in display order.
    items: Vec<SearchItem>,
    selected: usize,
    /// Id of a destructive command waiting for a second Enter.
    pending_confirmation: Option<String>,
    /// Bumped on every keystroke; stale file results are discarded.
    generation: u64,
    file_task: Option<Task<()>>,
    content_task: Option<Task<()>>,
    scroll: ScrollHandle,
    applied_height: Option<f32>,
    /// The window height being animated to fit the results, see
    /// [`Launcher::animated_height`].
    resize: Option<HeightAnimation>,
    /// The filters the file and content results were found with; when they
    /// change, those results are dropped instead of kept while typing.
    results_filters: Filters,
    /// Icon edge in physical pixels for the window's scale factor.
    icon_pixels: u32,
    scale_factor: f32,
    was_active: bool,
    /// The settings view, shown instead of the results while open.
    settings: Option<settings::SettingsView>,
    /// Holds the keyboard in the settings view (outside its text fields).
    settings_focus: FocusHandle,
    /// The snippet form, shown instead of the results while open.
    snippets: Option<snippets::SnippetView>,
    /// The snippets being written to disk.
    snippet_save: Option<snippets::PendingSave>,
    /// The clipboard history is shown instead of the search results.
    clipboard: bool,
    /// The kind of entry the history shows (<kbd>Ctrl</kbd>+<kbd>P</kbd>).
    clip_filter: lumen_core::clipboard::KindFilter,
    /// The notes or the snippets listed instead of the search results.
    library: library::LibraryState,
    /// The quicklink tag (`google` + Tab): the query is searched on its site.
    quicklink: Option<lumen_core::quicklinks::Link>,
    /// The translation tag (`traduci in inglese` + Tab): the query is
    /// translated.
    translate: translate::TranslateState,
    /// The maps tag (`mappa` + Tab) and the place asked for.
    maps: maps::MapsState,
    /// The GIF tag (`gifs` + Tab): the grid of GIPHY's GIFs.
    gifs: gifs::GifState,
    /// The emoji tag (`emoji` + Tab): the grid of emoji.
    emoji: emoji::EmojiState,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Launcher {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Launcher {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let input = cx.new(|cx| TextInput::new(i18n::t().placeholder, cx).hit_text_only());
        let mut subscriptions = vec![
            cx.subscribe(&input, |this, input, _: &TextChanged, cx| {
                let text = input.read(cx).text().to_owned();
                this.set_query(text, cx);
            }),
            cx.subscribe(&input, |this, _, _: &BackspaceAtStart, cx| {
                this.remove_last_tag(cx);
            }),
        ];
        if cx.global::<AppState>().config.hide_on_blur {
            // Only hide after the window has been active once: the activation
            // state can briefly read "inactive" while the popup is created.
            subscriptions.push(cx.observe_window_activation(window, |this, window, _| {
                if window.is_window_active() {
                    this.was_active = true;
                } else if this.was_active {
                    window.remove_window();
                }
            }));
        }
        window.focus(&input.focus_handle(cx), cx);
        Self {
            input,
            query: String::new(),
            filter: None,
            folder: None,
            folder_name: None,
            date: None,
            typed_date: None,
            fast_items: Vec::new(),
            file_items: Vec::new(),
            content_items: Vec::new(),
            sections: Vec::new(),
            conversion: None,
            weather: None,
            weather_loading: None,
            weather_task: None,
            wiki: None,
            wiki_loading: None,
            wiki_task: None,
            dictionary: None,
            dictionary_loading: None,
            dictionary_task: None,
            flight: None,
            flight_loading: None,
            flight_task: None,
            stock: None,
            stock_loading: None,
            stock_task: None,
            clocks: Vec::new(),
            clock_task: None,
            items: Vec::new(),
            selected: 0,
            pending_confirmation: None,
            generation: 0,
            file_task: None,
            content_task: None,
            scroll: ScrollHandle::new(),
            applied_height: None,
            resize: None,
            results_filters: Filters::default(),
            icon_pixels: scaled_pixels(theme::ICON_SIZE, window.scale_factor()),
            scale_factor: window.scale_factor(),
            was_active: false,
            settings: None,
            settings_focus: cx.focus_handle(),
            snippets: None,
            snippet_save: None,
            clipboard: false,
            clip_filter: lumen_core::clipboard::KindFilter::All,
            library: library::LibraryState::default(),
            quicklink: None,
            translate: translate::TranslateState::default(),
            maps: maps::MapsState::default(),
            gifs: gifs::GifState::default(),
            emoji: emoji::EmojiState::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Re-runs the current query, e.g. after the app index changed.
    pub fn refresh(&mut self, cx: &mut Context<'_, Self>) {
        if self.clipboard {
            self.show_clips(cx);
        } else if self.library().is_some() {
            self.show_library(cx);
        } else if self.quicklink.is_some() {
            self.show_quicklink(cx);
        } else if self.translate.command.is_some() {
            self.show_translation(cx);
        } else if self.maps.tagged {
            self.show_places(cx);
        } else if self.gifs.tagged {
            self.search_gifs(cx);
        } else if self.emoji.tagged {
            self.search_emoji(cx);
        } else if self.has_search() {
            self.run_fast_providers(cx);
            self.update_suffix(cx);
            self.update_weather(cx);
            self.update_wiki(cx);
            self.update_dictionary(cx);
            self.update_clock_timer(cx);
            self.rebuild(cx);
        }
        cx.notify();
    }

    /// Types `text` in the search bar, as if the user had.
    pub fn prefill(&mut self, text: String, cx: &mut Context<'_, Self>) {
        self.input
            .update(cx, |input, cx| input.set_text_at_end(text, cx));
    }

    fn set_query(&mut self, query: String, cx: &mut Context<'_, Self>) {
        self.query = query;
        self.generation += 1;
        self.pending_confirmation = None;
        if self.clipboard {
            self.selected = 0;
            self.show_clips(cx);
            return;
        }
        if self.library().is_some() {
            self.selected = 0;
            self.items.clear();
            self.show_library(cx);
            return;
        }
        if self.quicklink.is_some() {
            self.show_quicklink(cx);
            return;
        }
        if self.translate.command.is_some() {
            self.show_translation(cx);
            return;
        }
        if self.maps.tagged {
            self.selected = 0;
            self.show_places(cx);
            return;
        }
        if self.gifs.tagged {
            self.search_gifs(cx);
            return;
        }
        if self.emoji.tagged {
            self.search_emoji(cx);
            return;
        }
        self.typed_date = self.read_typed_date(cx);
        self.run_fast_providers(cx);
        self.update_suffix(cx);
        self.update_weather(cx);
        self.update_wiki(cx);
        self.update_dictionary(cx);
        self.update_clock_timer(cx);
        self.keep_matching_results(cx);
        self.items.clear();
        self.selected = 0;
        self.schedule_file_search(cx);
        self.schedule_content_search(cx);
        self.rebuild(cx);
    }

    /// While the new file and content results are on their way, keeps the
    /// old ones that still match the query, so the list does not empty and
    /// refill (and the window shrink and grow) at every keystroke.
    fn keep_matching_results(&mut self, cx: &App) {
        let filters = self.filters(cx);
        if filters != self.results_filters {
            self.results_filters = filters;
            self.file_items.clear();
            self.content_items.clear();
            return;
        }
        let text = self.search_text();
        let Some(query) = Query::parse(&text) else {
            // A tag alone lists everything: the old list stays valid.
            if !self.has_tag() {
                self.file_items.clear();
                self.content_items.clear();
            }
            return;
        };
        self.file_items
            .retain(|item| matcher::score(&query, &item.title).is_some());
        // Contents cannot be checked here: keep them only while they are
        // still being searched for (see `schedule_content_search`).
    }

    /// Whether there is something to search: text, or a tag alone.
    fn has_search(&self) -> bool {
        self.clipboard
            || self.library().is_some()
            || self.gifs.tagged
            || self.emoji.tagged
            || self.has_tag()
            || !self.query.trim().is_empty()
    }

    fn has_tag(&self) -> bool {
        self.filter.is_some() || self.folder.is_some() || self.date.is_some()
    }

    /// The date of the query ("pdf della settimana scorsa"), unless a date
    /// tag is already set, the query searches folders (`/`) or asks for
    /// the weather ("meteo oggi").
    fn read_typed_date(&self, cx: &App) -> Option<DateQuery> {
        if self.date.is_some() || self.is_folder_search() {
            return None;
        }
        let date = file_date::split(&self.query, file_date::Mode::Typing)?;
        let engine = &cx.global::<AppState>().engine;
        engine.weather_place(&self.query).is_none().then_some(date)
    }

    /// The period searched: the tag's, or the one written in the query.
    fn period(&self) -> Option<Period> {
        self.date.or(self.typed_date.as_ref().map(|d| d.period))
    }

    /// Whether the query starts with `/`: folders only.
    fn is_folder_search(&self) -> bool {
        file_filter::folder_query(&self.query).is_some()
    }

    /// The text matched against names: the query without its `/`, or
    /// without the date written in it.
    fn search_text(&self) -> String {
        if let Some(date) = &self.typed_date {
            return date.text.trim().to_owned();
        }
        file_filter::folder_query(&self.query)
            .unwrap_or(&self.query)
            .trim()
            .to_owned()
    }

    /// What the file search is limited to: the tags, or folders only (in
    /// the tagged folder) for a `/` search; and the result categories and
    /// places switched off in the settings.
    fn filters(&self, cx: &App) -> Filters {
        let hidden = Hidden::from_config(&cx.global::<AppState>().config);
        let modified = self.period().and_then(Period::current_range);
        if self.is_folder_search() {
            Filters {
                hidden,
                modified,
                ..Filters::folders_in(self.folder.clone())
            }
        } else {
            let typed_kind = self.typed_date.as_ref().and_then(|d| d.kind.clone());
            Filters {
                kind: self.filter.clone().or(typed_kind),
                folder: self.folder.clone(),
                hidden,
                modified,
            }
        }
    }

    /// Applications, commands, calculator and conversions: not while a
    /// tag is set or for a `/` search, which search files only.
    fn run_fast_providers(&mut self, cx: &mut Context<'_, Self>) {
        if self.has_tag() || self.is_folder_search() || self.typed_date.is_some() {
            self.fast_items.clear();
            self.conversion = None;
            self.clocks.clear();
            return;
        }
        let state = cx.global_mut::<AppState>();
        self.fast_items = state.engine.search(&self.query);
        self.conversion = state.engine.conversion(&self.query);
        self.clocks = state.engine.clock_answers(&self.query);
    }

    /// Sets or removes the file-type tag and searches again.
    fn set_filter(&mut self, filter: Option<FileFilter>, cx: &mut Context<'_, Self>) {
        let folder = self.folder.clone();
        self.set_tags(filter, folder, cx);
    }

    /// Sets both tags, updates the placeholder and searches again.
    fn set_tags(
        &mut self,
        filter: Option<FileFilter>,
        folder: Option<PathBuf>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.filter == filter && self.folder == folder {
            return;
        }
        if folder.is_none() {
            self.folder_name = None;
        }
        self.filter = filter;
        self.folder = folder;
        self.apply_tags(cx);
    }

    /// Sets or removes the date tag and searches again.
    fn set_date(&mut self, date: Option<Period>, cx: &mut Context<'_, Self>) {
        if self.date != date {
            self.date = date;
            self.apply_tags(cx);
        }
    }

    /// Removes every tag.
    fn clear_tags(&mut self, cx: &mut Context<'_, Self>) {
        self.date = None;
        self.filter = None;
        self.folder = None;
        self.folder_name = None;
        self.apply_tags(cx);
    }

    /// Updates the placeholder to the tags and searches again.
    fn apply_tags(&mut self, cx: &mut Context<'_, Self>) {
        let labels: Vec<String> = self
            .folder
            .as_deref()
            .map(|f| {
                self.folder_name
                    .clone()
                    .unwrap_or_else(|| file_filter::folder_label(f))
            })
            .into_iter()
            .chain(self.filter.as_ref().map(FileFilter::label))
            .chain(self.date.map(|d| d.label().to_owned()))
            .collect();
        let placeholder: SharedString = if labels.is_empty() {
            i18n::t().placeholder.into()
        } else {
            i18n::fill(i18n::t().filters.placeholder, labels.join(" · ")).into()
        };
        self.input
            .update(cx, |input, cx| input.set_placeholder(placeholder, cx));
        let query = self.query.clone();
        self.set_query(query, cx);
    }

    /// <kbd>Backspace</kbd> on an empty query: the last tag goes first
    /// (the date, the file type, then the folder).
    fn remove_last_tag(&mut self, cx: &mut Context<'_, Self>) {
        if self.clipboard {
            self.close_clipboard(cx);
        } else if self.library().is_some() {
            self.close_library(cx);
        } else if self.quicklink.is_some() {
            self.clear_quicklink(cx);
        } else if self.translate.command.is_some() {
            self.clear_translation(cx);
        } else if self.maps.tagged {
            self.clear_maps_tag(cx);
        } else if self.gifs.tagged {
            self.clear_gifs_tag(cx);
        } else if self.emoji.tagged {
            self.clear_emoji_tag(cx);
        } else if self.date.is_some() {
            self.set_date(None, cx);
        } else if self.filter.is_some() {
            self.set_filter(None, cx);
        } else {
            self.clear_tags(cx);
        }
    }

    /// The folder selected in a `/` search, which <kbd>Tab</kbd> would
    /// turn into the folder tag.
    fn selected_folder(&self) -> Option<(&SearchItem, &Path)> {
        if !self.is_folder_search() {
            return None;
        }
        let item = self.items.get(self.selected)?;
        match &item.action {
            Action::OpenPath(path) if item.kind == ItemKind::Folder => Some((item, path)),
            _ => None,
        }
    }

    /// <kbd>Tab</kbd>: `fattura pdf` becomes the tag PDF and the text
    /// `fattura`, like in Spotlight; otherwise the next result is selected.
    fn on_tab(&mut self, _: &TabPressed, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.is_in_snippets() {
            self.snippets_next(window, cx);
            return;
        }
        if self.is_in_settings() {
            self.settings_switch_pane(window, cx);
            return;
        }
        if self.clipboard || self.library().is_some() {
            self.select_next(&SelectNext, window, cx);
            return;
        }
        if self.gifs.tagged {
            self.move_in_grid(1, cx);
            return;
        }
        if self.emoji.tagged {
            self.move_in_emoji_grid(1, 0, cx);
            return;
        }
        // `emoji` + Tab: the emoji grid.
        if self.emoji_tab(cx) {
            return;
        }
        // `gifs` + Tab: the GIF grid. Before the file types: `gifs` is not
        // one, while `gif` stays the .gif files.
        if self.gifs_tab(cx) {
            return;
        }
        // `mappa` + Tab: the maps become the tag. With a key it wins over
        // the Google Maps quicklink (`mappe`, `maps`), which stays without.
        if Self::maps_has_key(cx) && self.maps_tab(cx) {
            return;
        }
        // `google` + Tab: the quicklink becomes the tag.
        if self.quicklink_tab(cx) {
            return;
        }
        // `traduci in inglese` + Tab: the languages become the tag.
        if self.translate_tab(cx) {
            return;
        }
        if self.maps_tab(cx) {
            return;
        }
        if let Some((item, path)) = self.selected_folder() {
            // `/documenti` + Tab: search inside the selected folder.
            let folder = path.to_owned();
            self.folder_name = Some(item.title.clone());
            self.query.clear();
            self.input
                .update(cx, |input, cx| input.set_text_at_end(String::new(), cx));
            let filter = self.filter.clone();
            self.set_tags(filter, Some(folder), cx);
            return;
        }
        if !self.is_folder_search()
            && self.date.is_none()
            && let Some(date) = file_date::split(&self.query, file_date::Mode::Tag)
        {
            // `pdf di ieri` + Tab: the tags PDF and Ieri, no text.
            if self.filter.is_none() {
                self.filter = date.kind;
            }
            self.set_date(Some(date.period), cx);
            self.input
                .update(cx, |input, cx| input.set_text_at_end(date.text, cx));
            return;
        }
        if !self.is_folder_search()
            && let Some((rest, filter)) = file_filter::split_last_word(&self.query)
        {
            self.filter = None; // set_filter below always searches again
            self.set_filter(Some(filter), cx);
            self.input
                .update(cx, |input, cx| input.set_text_at_end(rest, cx));
            return;
        }
        self.select_next(&SelectNext, window, cx);
    }

    /// Like Spotlight, the answer of a calculation, conversion or world
    /// clock question follows the query inside the search bar (`5+2 = 7`,
    /// `7km = 4,35 miglia`, `ora a Tokyo = 04:45 · Domani`);
    /// a last word that is a file type gets the Tab hint (`pdf  Tab: solo PDF`),
    /// and so does the folder selected by a `/` search (`Tab: cerca in Documenti`).
    fn update_suffix(&mut self, cx: &mut Context<'_, Self>) {
        let quicklink_hint = self.quicklink_hint(cx);
        let translate_hint = self.translate_hint(cx);
        let maps_hint = self.maps_hint(cx);
        // The same priority as Tab's.
        let link_hint = if Self::maps_has_key(cx) {
            maps_hint.or(quicklink_hint)
        } else {
            quicklink_hint.or(maps_hint)
        };
        let link_hint = self
            .gifs_hint(cx)
            .or_else(|| self.emoji_hint(cx))
            .or(link_hint);
        if self.is_folder_search() {
            let hint = self.selected_folder().map(|(item, _)| {
                SharedString::from(i18n::fill(i18n::t().filters.folder_hint, &item.title))
            });
            self.input
                .update(cx, |input, cx| input.set_suffix(hint, cx));
            return;
        }
        let answer = self
            .fast_items
            .iter()
            .find(|i| i.kind == ItemKind::Calculator)
            .map(|i| {
                // A typed hex colour is answered with its RGB, any other
                // notation with its hex.
                let typed_hex = i.id == COLOR_ID && self.query.trim_start().starts_with('#');
                let answer = if typed_hex { &i.subtitle } else { &i.title };
                SharedString::from(format!("= {answer}"))
            })
            .or_else(|| {
                let clock = self.clocks.first()?;
                Some(format!("= {}", clock.inline()).into())
            })
            .or_else(|| {
                // Like Spotlight: "steve jobs — Steve Jobs — Wikipedia".
                let article = self
                    .fast_items
                    .iter()
                    .find(|i| i.kind == ItemKind::Knowledge)
                    .filter(|i| matches!(i.action, Action::OpenUrl(_)))?;
                Some(format!("— {} — {}", article.title, wiki::text().section).into())
            })
            .or_else(|| {
                let word = self
                    .fast_items
                    .iter()
                    .find(|i| i.kind == ItemKind::Definition)
                    .filter(|i| i.secondary_action.is_some())?;
                Some(
                    format!(
                        "— {} — {}",
                        word.title,
                        lumen_core::dictionary::text().section
                    )
                    .into(),
                )
            })
            // "traduci in inglese  Tab: traduci in inglese"
            .or(translate_hint)
            // "google  Tab: cerca su Google", "mappa  Tab: cerca nelle mappe"
            .or(link_hint)
            .or_else(|| {
                // "file di ieri  Tab: solo Ieri"
                let date = self.typed_date.as_ref()?;
                Some(i18n::fill(i18n::t().filters.hint, date.period.label()).into())
            })
            .or_else(|| {
                let (_, filter) = file_filter::split_last_word(&self.query)?;
                Some(i18n::fill(i18n::t().filters.hint, filter.label()).into())
            });
        self.input
            .update(cx, |input, cx| input.set_suffix(answer, cx));
    }

    /// Reads the forecast of the place asked for, downloading it on a
    /// background thread (after a short pause in typing) when missing or
    /// old; the results are refreshed when it arrives.
    fn update_weather(&mut self, cx: &mut Context<'_, Self>) {
        let state = cx.global::<AppState>();
        let Some(place) = state.engine.weather_place(&self.query) else {
            self.weather = None;
            return;
        };
        let (lookup, needs_fetch) = state.weather.lookup(&place);
        let loading = self.weather_loading.as_deref() == Some(place.as_str());
        if needs_fetch && !loading {
            let service = state.weather.clone();
            let http = state.http.clone();
            let wanted = place.clone();
            self.weather_loading = Some(place.clone());
            self.weather_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(WEATHER_DEBOUNCE).await;
                let still_wanted = this
                    .update(cx, |this, _| {
                        this.weather.as_ref().is_some_and(|(p, _)| *p == wanted)
                    })
                    .unwrap_or(false);
                if still_wanted {
                    let place = wanted.clone();
                    cx.background_executor()
                        .spawn(async move { service.fetch(http.as_ref(), &place) })
                        .await;
                }
                let _ = this.update(cx, |this, cx| {
                    this.weather_task = None;
                    this.weather_loading = None;
                    if still_wanted {
                        this.refresh(cx);
                    }
                });
            }));
        }
        self.weather = Some((place, lookup));
    }

    /// Reads the article about the topic asked for, downloading it on a
    /// background thread (after a short pause in typing) when missing or
    /// old; the results are refreshed when it arrives. Its picture is then
    /// decoded into the preview cache.
    fn update_wiki(&mut self, cx: &mut Context<'_, Self>) {
        let state = cx.global::<AppState>();
        let Some(topic) = state.engine.wiki_topic(&self.query) else {
            self.wiki = None;
            return;
        };
        let (lookup, needs_fetch) = state.wiki.lookup(&topic);
        let loading = self.wiki_loading.as_deref() == Some(topic.as_str());
        if needs_fetch && !loading {
            let service = state.wiki.clone();
            let http = state.http.clone();
            let wanted = topic.clone();
            self.wiki_loading = Some(topic.clone());
            // Open the connection during the pause in typing.
            let (warm_service, warm_http) = (service.clone(), http.clone());
            cx.background_executor()
                .spawn(async move { warm_service.warm_up(warm_http.as_ref()) })
                .detach();
            self.wiki_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(WIKI_DEBOUNCE).await;
                let still_wanted = this
                    .update(cx, |this, _| {
                        this.wiki.as_ref().is_some_and(|(t, _)| *t == wanted)
                    })
                    .unwrap_or(false);
                if still_wanted {
                    let topic = wanted.clone();
                    cx.background_executor()
                        .spawn(async move { service.fetch(http.as_ref(), &topic) })
                        .await;
                }
                let _ = this.update(cx, |this, cx| {
                    this.wiki_task = None;
                    this.wiki_loading = None;
                    if still_wanted {
                        this.refresh(cx);
                    }
                });
            }));
        }
        if let wiki::Lookup::Ready(article) = &lookup
            && let Some(thumbnail) = &article.thumbnail
        {
            icons::request_encoded(thumbnail.url.clone(), thumbnail.bytes.clone(), cx);
        }
        self.wiki = Some((topic, lookup));
    }

    /// The article shown by the row `item`, once downloaded.
    fn wiki_article(&self, item: &SearchItem) -> Option<&Article> {
        match &self.wiki {
            Some((_, wiki::Lookup::Ready(article))) if item.kind == ItemKind::Knowledge => {
                Some(article)
            }
            _ => None,
        }
    }

    /// While a world clock is shown, searches again when the minute
    /// changes, so the time on screen stays current.
    fn update_clock_timer(&mut self, cx: &mut Context<'_, Self>) {
        if self.clocks.is_empty() {
            self.clock_task = None;
            return;
        }
        if self.clock_task.is_some() {
            return;
        }
        self.clock_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(until_next_minute()).await;
                if this.update(cx, Self::refresh).is_err() {
                    break;
                }
            }
        }));
    }

    /// The world clock answer shown by the row `item`.
    fn clock_answer(&self, item: &SearchItem) -> Option<&Answer> {
        (item.kind == ItemKind::Clock).then_some(())?;
        self.clocks.iter().find(|a| a.id == item.id)
    }

    /// Asks Windows Search for files containing the query, after a longer
    /// pause than the name search: it is slower, and its results come
    /// below the names, so they never delay them.
    fn schedule_content_search(&mut self, cx: &mut Context<'_, Self>) {
        self.content_task = None;
        let state = cx.global::<AppState>();
        let config = &state.config.file_search;
        let query = if self.typed_date.is_some() {
            self.search_text()
        } else {
            self.query.trim().to_owned()
        };
        let answered = self.fast_items.iter().any(|i| {
            matches!(
                i.kind,
                ItemKind::Calculator | ItemKind::Clock | ItemKind::Weather
            )
        });
        let answered = answered
            || self.is_explicit_flight()
            || self.is_explicit_stock()
            || self.is_explicit_place();
        let too_short = query.chars().count() < content_search::MIN_QUERY_CHARS;
        let folders_only = self.is_folder_search();
        if !config.enabled || !config.contents || answered || too_short || folders_only {
            self.content_items.clear();
            return;
        }
        let searcher = state.content_searcher.clone();
        let filters = self.filters(cx);
        let exclude = config.exclude.clone();
        let generation = self.generation;
        let debounce = Duration::from_millis(config.debounce_ms.max(CONTENT_DEBOUNCE_MS));
        let limit = state.config.max_results_per_section;

        self.content_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(debounce).await;
            let result = cx
                .background_executor()
                .spawn(async move {
                    // Ask for more, as hidden and excluded files are dropped.
                    searcher.search(&query, &filters, limit * 3).map(|paths| {
                        paths
                            .into_iter()
                            .filter(|p| {
                                content_search::is_wanted(p, &exclude) && filters.keeps(p, false)
                            })
                            .take(limit)
                            .collect::<Vec<_>>()
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.content_task = None;
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(paths) => {
                        this.content_items = cx.global::<AppState>().engine.rank_contents(paths);
                        this.rebuild(cx);
                    }
                    Err(err) => log::warn!("content search failed: {err}"),
                }
            });
        }));
    }

    fn schedule_file_search(&mut self, cx: &mut Context<'_, Self>) {
        self.file_task = None;
        let state = cx.global::<AppState>();
        let config = state.config.file_search.clone();
        let query = self.search_text();
        let filters = self.filters(cx);
        let is_calculation = self
            .fast_items
            .iter()
            .any(|i| i.kind == ItemKind::Calculator);
        let too_short = filters.is_empty() && query.chars().count() < config.min_query_len;
        if !config.enabled || is_calculation || too_short {
            self.file_items.clear();
            return;
        }
        let searcher = state.file_searcher.clone();
        let generation = self.generation;
        let debounce = Duration::from_millis(config.debounce_ms);
        let limit = config.max_results;

        self.file_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(debounce).await;
            let result = cx
                .background_executor()
                .spawn(async move { searcher.search(&query, &filters, limit) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.file_task = None;
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(hits) => {
                        this.file_items = cx.global::<AppState>().engine.rank_files(hits);
                        this.rebuild(cx);
                    }
                    Err(err) => log::warn!("file search failed: {err}"),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Recomputes sections, keeping the selected item if it is still shown.
    fn rebuild(&mut self, cx: &mut Context<'_, Self>) {
        let selected_id = self.items.get(self.selected).map(|i| i.id.clone());
        let mut seen = HashSet::new();
        let all: Vec<SearchItem> = self
            .fast_items
            .iter()
            .chain(&self.file_items)
            .chain(&self.content_items)
            .filter(|item| seen.insert(item.id.clone()))
            .cloned()
            .collect();
        self.sections = build_sections(all);
        self.items = self
            .sections
            .iter()
            .flat_map(|s| s.items.iter().cloned())
            .collect();
        self.selected = selected_id
            .and_then(|id| self.items.iter().position(|i| i.id == id))
            .unwrap_or(0);
        let sources: Vec<String> = self
            .items
            .iter()
            .filter_map(SearchItem::icon_source)
            .collect();
        icons::request(sources, self.icon_pixels, cx);
        self.update_preview(cx);
        if self.is_folder_search() {
            self.update_suffix(cx);
        }
        cx.notify();
    }

    /// Loads what the preview of the selected item needs: its large
    /// picture, and the file details of every result (selected first), so
    /// moving the selection shows them without waiting.
    fn update_preview(&mut self, cx: &mut Context<'_, Self>) {
        self.update_flight(cx);
        self.update_stock(cx);
        self.update_places(cx);
        let Some(item) = self.items.get(self.selected) else {
            return;
        };
        if let Some(source) = item.preview_source() {
            icons::request_preview(source, self.preview_pixels(), cx);
        }
        if self.clipboard {
            let item = item.clone();
            clipboard::request_clip_preview(
                &item,
                self.scale_factor,
                self.preview_pixels(),
                self.icon_pixels,
                cx,
            );
            return;
        }
        let paths: Vec<PathBuf> = std::iter::once(item)
            .chain(&self.items)
            .filter_map(|i| i.preview_path().map(Path::to_owned))
            .collect();
        details::request(paths, cx);
    }

    fn preview_pixels(&self) -> u32 {
        scaled_pixels(theme::PREVIEW_SIZE, self.scale_factor)
    }

    fn select(&mut self, index: usize, cx: &mut Context<'_, Self>) {
        if self.items.is_empty() {
            return;
        }
        self.selected = index % self.items.len();
        self.pending_confirmation = None;
        self.scroll.scroll_to_item(self.row_of(self.selected));
        self.update_preview(cx);
        if self.is_folder_search() {
            self.update_suffix(cx);
        }
        cx.notify();
    }

    /// Index of the item's element among the list's children (headers included).
    fn row_of(&self, item_index: usize) -> usize {
        let mut remaining = item_index;
        let mut row = 0;
        for section in &self.sections {
            row += 1; // header
            if remaining < section.items.len() {
                return row + remaining;
            }
            remaining -= section.items.len();
            row += section.items.len();
        }
        row
    }

    fn select_next(&mut self, _: &SelectNext, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.is_in_snippets() {
            self.snippets_next(window, cx);
            return;
        }
        if self.is_in_settings() {
            self.settings_move(true, window, cx);
            return;
        }
        if self.gifs.tagged {
            #[allow(clippy::cast_possible_wrap, reason = "four columns")]
            self.move_in_grid(gifs::COLUMNS as isize, cx);
            return;
        }
        if self.emoji.tagged {
            self.move_in_emoji_grid(0, 1, cx);
            return;
        }
        self.select(self.selected + 1, cx);
    }

    fn select_previous(
        &mut self,
        _: &SelectPrevious,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.is_in_snippets() {
            self.snippets_previous(window, cx);
            return;
        }
        if self.is_in_settings() {
            self.settings_move(false, window, cx);
            return;
        }
        if self.gifs.tagged {
            #[allow(clippy::cast_possible_wrap, reason = "four columns")]
            self.move_in_grid(-(gifs::COLUMNS as isize), cx);
            return;
        }
        if self.emoji.tagged {
            self.move_in_emoji_grid(0, -1, cx);
            return;
        }
        let len = self.items.len().max(1);
        self.select(self.selected + len - 1, cx);
    }

    fn on_back_tab(&mut self, _: &BackTabPressed, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.quicklink_form_open() {
            self.quicklink_form_move(false, window, cx);
        } else if self.is_in_settings() {
            self.settings_switch_pane(window, cx);
        } else if self.gifs.tagged {
            self.move_in_grid(-1, cx);
        } else if self.emoji.tagged {
            self.move_in_emoji_grid(-1, 0, cx);
        } else {
            self.select_previous(&SelectPrevious, window, cx);
        }
    }

    fn on_confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.is_in_snippets() {
            self.snippets_confirm(window, cx);
            return;
        }
        if self.is_in_settings() {
            self.settings_confirm(window, cx);
            return;
        }
        self.confirm(false, window, cx);
    }

    fn decrease(&mut self, _: &Decrease, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.gifs.tagged && !self.is_in_settings() {
            self.move_in_grid(-1, cx);
            return;
        }
        if self.emoji.tagged && !self.is_in_settings() {
            self.move_in_emoji_grid(-1, 0, cx);
            return;
        }
        self.settings_step(false, window, cx);
    }

    fn increase(&mut self, _: &Increase, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.gifs.tagged && !self.is_in_settings() {
            self.move_in_grid(1, cx);
            return;
        }
        if self.emoji.tagged && !self.is_in_settings() {
            self.move_in_emoji_grid(1, 0, cx);
            return;
        }
        self.settings_step(true, window, cx);
    }

    fn on_confirm_secondary(
        &mut self,
        _: &ConfirmSecondary,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.is_in_snippets() {
            self.snippets_save(window, cx);
            return;
        }
        if self.is_in_settings() {
            self.settings_confirm(window, cx);
            return;
        }
        self.confirm(true, window, cx);
    }

    /// <kbd>Esc</kbd> clears the query first, then the tag, then hides
    /// the window; in the settings view it goes back to the search.
    fn dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.is_in_snippets() {
            self.snippets_dismiss(window, cx);
        } else if self.is_in_settings() {
            self.settings_dismiss(window, cx);
        } else if !self.query.is_empty() {
            self.input.update(cx, TextInput::clear);
        } else if self.clipboard {
            self.close_clipboard(cx);
        } else if self.library().is_some() {
            self.close_library(cx);
        } else if self.quicklink.is_some() {
            self.clear_quicklink(cx);
        } else if self.translate.command.is_some() {
            self.clear_translation(cx);
        } else if self.maps.tagged {
            self.clear_maps_tag(cx);
        } else if self.gifs.tagged {
            self.clear_gifs_tag(cx);
        } else if self.emoji.tagged {
            self.clear_emoji_tag(cx);
        } else if self.has_tag() {
            self.clear_tags(cx);
        } else {
            window.remove_window();
        }
    }

    fn delete_item(&mut self, _: &DeleteItem, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.clipboard {
            self.delete_clip(cx);
            return;
        }
        if self.is_in_settings() {
            self.delete_quicklink(cx);
            return;
        }
        self.library_delete(cx);
    }

    fn confirm(&mut self, secondary: bool, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.gifs.tagged {
            self.gifs_confirm(!secondary, window, cx);
            return;
        }
        if self.emoji.tagged {
            self.emoji_confirm(!secondary, window, cx);
            return;
        }
        // `emoji cuore`: the grid.
        if self
            .items
            .get(self.selected)
            .is_some_and(|i| i.kind == ItemKind::Emoji)
        {
            let words = self.items[self.selected].title.clone();
            self.open_emoji(words, cx);
            return;
        }
        let Some(item) = self.items.get(self.selected).cloned() else {
            return;
        };
        let action = if secondary {
            item.secondary_action
                .clone()
                .unwrap_or_else(|| item.action.clone())
        } else {
            item.action.clone()
        };
        let destructive = match &action {
            Action::System(command) => command.requires_confirmation(),
            Action::Clipboard(lumen_core::ClipboardCommand::Clear) => true,
            _ => false,
        };
        if destructive && self.pending_confirmation.as_deref() != Some(item.id.as_str()) {
            self.pending_confirmation = Some(item.id);
            cx.notify();
            return;
        }

        // A translation not there yet: nothing to copy.
        if matches!(&action, Action::CopyToClipboard(text) if text.is_empty()) {
            return;
        }
        if self.clipboard_confirm(&action, window, cx) || self.library_confirm(&action, window, cx)
        {
            return;
        }
        state::record_use(&item, cx);
        match action {
            // The row asking for a Geoapify key: its option.
            Action::System(SystemCommand::LumenSettings) if item.kind == ItemKind::Place => {
                self.open_settings_at(lumen_core::settings::Group::Maps, window, cx);
                return;
            }
            // The row asking for a GIPHY key: its option.
            Action::System(SystemCommand::LumenSettings) if item.kind == ItemKind::Gif => {
                self.open_settings_at(lumen_core::settings::Group::Gifs, window, cx);
                return;
            }
            // `gifs gatti`: the grid, instead of giphy.com.
            Action::OpenUrl(_) if item.kind == ItemKind::Gif => {
                self.open_gifs(item.title, cx);
                return;
            }
            Action::System(SystemCommand::LumenSettings) => {
                self.open_settings(window, cx);
                return;
            }
            Action::Snippets(command) => {
                self.open_snippets(command, window, cx);
                return;
            }
            // "Open notes": their list, like Raycast's.
            Action::Notes(lumen_core::NoteCommand::Open) => {
                self.open_library(library::Library::Notes, None, window, cx);
                return;
            }
            Action::Notes(lumen_core::NoteCommand::Create) => {
                window.remove_window();
                cx.defer(|cx| super::notes::open(super::notes::Target::New, cx));
                return;
            }
            Action::Timers(command) => {
                window.remove_window();
                cx.defer(move |cx| super::timers::run(command, cx));
                return;
            }
            Action::OpenNote(id) => {
                window.remove_window();
                cx.defer(move |cx| super::notes::open(super::notes::Target::Note(id), cx));
                return;
            }
            Action::CopyToClipboard(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Action::System(SystemCommand::QuitLumen) => {
                cx.quit();
                return;
            }
            // Picked once the launcher is gone (closed below).
            Action::System(SystemCommand::PickColor) => cx.defer(super::pick_color),
            Action::System(SystemCommand::ResetWindowPosition) => {
                super::position::reset();
                // Opens again at once, where it now belongs.
                window.remove_window();
                cx.defer(super::open_launcher);
                return;
            }
            other => state::execute(other, cx),
        }
        window.remove_window();
    }

    fn desired_height(&self) -> f32 {
        if self.is_in_settings()
            || self.is_in_snippets()
            || self.clipboard
            || self.library().is_some()
        {
            return theme::INPUT_HEIGHT + 1. + theme::MAX_LIST_HEIGHT + theme::FOOTER_HEIGHT;
        }
        if self.gifs.tagged {
            return Self::gifs_height();
        }
        if self.emoji.tagged {
            return Self::emoji_height();
        }
        if !self.has_search() {
            return theme::INPUT_HEIGHT;
        }
        #[allow(clippy::cast_precision_loss, reason = "a handful of rows")]
        let rows = self.sections.len() as f32 * theme::SECTION_HEADER_HEIGHT
            + self.items.len() as f32 * theme::ITEM_HEIGHT;
        let mut list = (rows + 2. * theme::LIST_PADDING).min(theme::MAX_LIST_HEIGHT);
        if !self.items.is_empty() {
            list = list.max(theme::DETAIL_MIN_HEIGHT);
        }
        if self
            .items
            .get(self.selected)
            .is_some_and(|i| i.kind == ItemKind::Weather)
        {
            list = list.max(theme::WEATHER_MIN_HEIGHT);
        }
        if self.items.get(self.selected).is_some_and(|i| {
            matches!(
                i.kind,
                ItemKind::Knowledge | ItemKind::Definition | ItemKind::Translation
            )
        }) {
            list = list.max(theme::WIKI_MIN_HEIGHT);
        }
        if self
            .items
            .get(self.selected)
            .is_some_and(|i| i.kind == ItemKind::Flight)
        {
            list = list.max(theme::FLIGHT_MIN_HEIGHT);
        }
        if self
            .items
            .get(self.selected)
            .is_some_and(|i| i.kind == ItemKind::Stock)
        {
            list = list.max(theme::STOCK_MIN_HEIGHT);
        }
        if self
            .items
            .get(self.selected)
            .is_some_and(|i| i.kind == ItemKind::Place)
        {
            list = list.max(theme::PLACE_MIN_HEIGHT);
        }
        theme::INPUT_HEIGHT + 1. + list + theme::FOOTER_HEIGHT
    }

    /// What is still loading or has failed (apps being listed, the file
    /// index starting, scanning or failed); nothing once all is ready.
    fn status_text(cx: &App) -> Option<SharedString> {
        let state = cx.global::<AppState>();
        let apps = state
            .indexing_apps
            .then(|| i18n::t().indexing_apps.to_owned());
        let parts: Vec<String> = apps
            .into_iter()
            .chain(state.file_searcher.status())
            .collect();
        (!parts.is_empty()).then(|| parts.join(" · ").into())
    }

    fn render_item(
        &self,
        index: usize,
        item: &SearchItem,
        cx: &mut Context<'_, Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let selected = index == self.selected;
        let awaiting_confirmation =
            selected && self.pending_confirmation.as_deref() == Some(item.id.as_str());
        let hint: SharedString = if awaiting_confirmation {
            i18n::t().confirm_again.into()
        } else {
            format!("{}  ↵", item.action_hint()).into()
        };
        div()
            .id(("item", index))
            .h(px(theme::ITEM_HEIGHT))
            // Same height however many results: the list scrolls.
            .flex_none()
            .mx_2()
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded_md()
            .cursor_pointer()
            .when(selected, |d| d.bg(theme::selected()))
            .when(!selected, |d| d.hover(|s| s.bg(theme::hover())))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.selected = index;
                this.confirm(false, window, cx);
            }))
            .child(self.render_icon(item, cx))
            // One line, like Spotlight: the name alone. Paths and other
            // details are in the preview panel; only answers (weather,
            // time, Wikipedia…) keep a short detail in grey after a dash.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_none()
                            .max_w(gpui::relative(0.9))
                            .text_size(px(14.5))
                            .truncate()
                            .child(item.title.clone()),
                    )
                    .when_some(row_detail(item), |d, detail| {
                        d.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.5))
                                .text_color(theme::muted())
                                .truncate()
                                .child(format!("— {detail}")),
                        )
                    }),
            )
            .when(selected && item.id != clipboard::EMPTY_ID, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(if awaiting_confirmation {
                            theme::warning()
                        } else {
                            theme::muted()
                        })
                        .child(hint),
                )
            })
    }
}

impl Launcher {
    /// The item's own icon once loaded, otherwise a glyph on a tile.
    fn render_icon(&self, item: &SearchItem, cx: &App) -> gpui::AnyElement {
        // A colour, or a copied colour: the colour itself, like Raycast.
        if let Some(color) = item_color(item) {
            return color_swatch(color)
                .size(px(theme::ICON_SIZE))
                .flex_none()
                .rounded_md()
                .into_any_element();
        }
        // An article's own picture, cropped to the icon's square.
        let picture = self
            .wiki_article(item)
            .and_then(|a| a.thumbnail.as_ref())
            .and_then(|t| cx.global::<AppState>().images.previews.get(&t.url));
        if let Some(image) = picture {
            return img(image)
                .size(px(theme::ICON_SIZE))
                .flex_none()
                .rounded_md()
                .object_fit(gpui::ObjectFit::Cover)
                .into_any_element();
        }
        let image = item
            .icon_source()
            .and_then(|source| cx.global::<AppState>().images.icons.get(&source));
        if let Some(image) = image {
            return img(image)
                .size(px(theme::ICON_SIZE))
                .flex_none()
                .into_any_element();
        }
        // A Windows setting: its glyph in the Settings app's icon font.
        let setting = cx.global::<AppState>().system_settings.glyph(item);
        div()
            .size(px(theme::ICON_SIZE))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(theme::icon_background())
            .text_size(px(13.))
            .when_some(setting, |d, glyph| {
                d.font_family(glyph.font.family()).text_size(px(16.))
            })
            .child(
                setting.map_or_else(|| self.glyph_for(item), |glyph| glyph.ch.to_string().into()),
            )
            .into_any_element()
    }

    fn glyph_for(&self, item: &SearchItem) -> SharedString {
        match (&self.conversion, &self.weather) {
            (Some(conversion), _) if item.id == CONVERSION_ID => conversion.category.glyph().into(),
            (_, Some((_, Lookup::Ready(w)))) if item.kind == ItemKind::Weather => {
                weather::icon(w.now().code, w.now().is_day).into()
            }
            _ => self
                .clock_answer(item)
                .map_or_else(|| glyph_for(item), |a| a.reading.face().into()),
        }
    }

    /// The panel right of the results: the conversion when its row is
    /// selected, otherwise the preview of the selected item.
    fn render_side_panel(&self, cx: &App) -> Option<gpui::AnyElement> {
        let selected = self.items.get(self.selected)?;
        if selected.id == CONVERSION_ID
            && let Some(conversion) = &self.conversion
        {
            return Some(Self::render_conversion(conversion).into_any_element());
        }
        if selected.id == COLOR_ID
            && let Some(color) = Color::parse(&selected.title)
        {
            return Some(render_color(color));
        }
        if selected.kind == ItemKind::Calculator {
            return Some(Self::render_calculation(selected).into_any_element());
        }
        if selected.kind == ItemKind::Snippet {
            return Some(library::render_snippet_panel(selected));
        }
        if let Some(panel) = clipboard::render_clip_panel(selected, cx) {
            return Some(panel);
        }
        if selected.kind == ItemKind::Note
            && let Action::OpenNote(id) = &selected.action
            && let Some(note) = cx.global::<AppState>().notes.store.get(id)
        {
            return Some(library::render_note_panel(&note));
        }
        if selected.kind == ItemKind::Weather
            && let Some((place, lookup)) = &self.weather
        {
            let day = match lookup {
                Lookup::Ready(w) => weather::parse_query(&self.query)
                    .and_then(|q| q.when)
                    .and_then(|when| w.day_index(when)),
                _ => None,
            };
            return Some(Self::render_weather(place, lookup, day).into_any_element());
        }
        if let Some(answer) = self.clock_answer(selected) {
            return Some(Self::render_clock(answer).into_any_element());
        }
        if selected.kind == ItemKind::Flight
            && let Some((code, lookup)) = &self.flight
        {
            return Some(Self::render_flight(code, lookup));
        }
        if selected.kind == ItemKind::Stock
            && let Some((query, lookup)) = &self.stock
        {
            return Some(Self::render_stock(query, lookup));
        }
        if selected.kind == ItemKind::Place {
            return Some(self.render_place_panel(selected, cx));
        }
        if selected.kind == ItemKind::Knowledge
            && let Some((topic, lookup)) = &self.wiki
        {
            return Some(Self::render_wiki(topic, lookup, cx));
        }
        if selected.kind == ItemKind::Definition
            && let Some((word, lookup)) = &self.dictionary
        {
            return Some(Self::render_dictionary(word, lookup, cx));
        }
        if selected.kind == ItemKind::Translation
            && let Some(panel) = self.render_translation()
        {
            return Some(panel);
        }
        Some(self.render_preview(selected, cx).into_any_element())
    }

    /// For a Windows setting: adds its page and keywords to the preview
    /// and returns its glyph.
    fn setting_preview(
        item: &SearchItem,
        preview: &mut preview::Preview,
        cx: &App,
    ) -> Option<lumen_core::system_settings::Glyph> {
        if item.kind != ItemKind::Setting {
            return None;
        }
        let settings = &cx.global::<AppState>().system_settings;
        if let Some(entry) = item
            .id
            .strip_prefix("setting:")
            .and_then(|id| settings.index.get(id))
        {
            preview.rows.extend(preview::setting_rows(&entry));
        }
        settings.glyph(item)
    }

    /// Spotlight-style preview: large picture, name, kind, then facts.
    fn render_preview(&self, item: &SearchItem, cx: &App) -> impl IntoElement {
        let details = item
            .preview_path()
            .and_then(|path| cx.global::<AppState>().details.get(path));
        let mut preview = preview::build(item, details.as_deref());
        let setting = Self::setting_preview(item, &mut preview, cx);
        let picture = item
            .preview_source()
            .and_then(|source| cx.global::<AppState>().images.previews.get(&source));
        let picture = match picture {
            Some(image) => img(image).size(px(theme::PREVIEW_SIZE)).into_any_element(),
            None => div()
                .size(px(96.))
                .rounded_xl()
                .bg(theme::icon_background())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(44.))
                .when_some(setting, |d, glyph| d.font_family(glyph.font.family()))
                .child(
                    setting
                        .map_or_else(|| self.glyph_for(item), |glyph| glyph.ch.to_string().into()),
                )
                .into_any_element(),
        };
        let rows = preview.rows.iter().map(|(label, value)| {
            div()
                .flex()
                .gap_3()
                .child(
                    div()
                        .w(px(100.))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .text_color(theme::muted())
                        .child(*label),
                )
                .child(div().flex_1().min_w_0().line_clamp(3).child(value.clone()))
        });
        div()
            .w(px(theme::DETAIL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme::divider())
            .flex()
            .flex_col()
            .items_center()
            .px_5()
            .child(
                div()
                    .h(px(theme::PREVIEW_SIZE + 40.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(picture),
            )
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(20.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .line_clamp(2)
                    .child(preview.title.clone()),
            )
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(13.))
                    .text_color(theme::muted())
                    .truncate()
                    .child(preview.subtitle.clone()),
            )
            .when(!preview.rows.is_empty(), |d| {
                d.child(
                    div()
                        .w_full()
                        .h(px(1.))
                        .flex_none()
                        .my_4()
                        .bg(theme::divider()),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_size(px(12.))
                        .children(rows),
                )
            })
    }

    /// Spotlight-style weather: conditions and temperature, the next
    /// hours in a row, then one line per day; the data credit at the bottom.
    fn render_weather(place: &str, lookup: &Lookup, day: Option<usize>) -> gpui::AnyElement {
        let m = i18n::t();
        let panel = || {
            div()
                .w(px(theme::DETAIL_WIDTH))
                .flex_none()
                .h_full()
                .border_l_1()
                .border_color(theme::divider())
                .flex()
                .flex_col()
        };
        let message = |glyph: &'static str, title: String, detail: SharedString| {
            panel()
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
                .into_any_element()
        };
        match lookup {
            Lookup::Ready(w) => panel()
                .child(Self::render_forecast(w, day))
                .into_any_element(),
            Lookup::Pending => message(
                "🌤️",
                i18n::fill(m.weather_in, place),
                m.weather_loading.into(),
            ),
            Lookup::NotFound => message(
                "🗺️",
                m.weather_not_found.to_owned(),
                i18n::fill(m.weather_no_place, place).into(),
            ),
            Lookup::Failed(error) => message(
                "⚠️",
                m.weather_unavailable.to_owned(),
                SharedString::from(error.clone()),
            ),
        }
    }

    /// Spotlight-style knowledge panel: title and short description, the
    /// article's picture, its introduction, then the source and licence.
    fn render_wiki(topic: &str, lookup: &wiki::Lookup, cx: &App) -> gpui::AnyElement {
        let t = wiki::text();
        let panel = div()
            .w(px(theme::DETAIL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme::divider())
            .flex()
            .flex_col();
        let (glyph, title, detail) = match lookup {
            wiki::Lookup::Ready(article) => {
                return panel
                    .child(Self::render_article(article, cx))
                    .into_any_element();
            }
            wiki::Lookup::Pending => ("📖", topic.to_owned(), t.loading.to_owned()),
            wiki::Lookup::NotFound => (
                "🔎",
                t.not_found.to_owned(),
                i18n::fill(t.no_article, topic),
            ),
            wiki::Lookup::Failed(error) => ("⚠️", t.unavailable.to_owned(), error.clone()),
        };
        panel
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
            .into_any_element()
    }

    /// Like Spotlight in Yosemite: title and description on the left, the
    /// introduction flowing around the picture on the right and then below
    /// it, the key facts as a table, and a last line opening the article.
    fn render_article(article: &Article, cx: &App) -> impl IntoElement + use<> {
        let picture = article.thumbnail.as_ref().and_then(|thumb| {
            let image = cx.global::<AppState>().images.previews.get(&thumb.url)?;
            // Fit in the box, keeping the proportions.
            #[allow(clippy::cast_precision_loss, reason = "a few hundred pixels")]
            let (w, h) = (thumb.width.max(1) as f32, thumb.height.max(1) as f32);
            let scale = (WIKI_PICTURE_WIDTH / w).min(WIKI_PICTURE_HEIGHT / h);
            Some((image, (w * scale).round(), (h * scale).round()))
        });
        let rule = || {
            div()
                .w_full()
                .h(px(1.))
                .flex_none()
                .my_2()
                .bg(theme::divider())
        };
        let paragraph = |text: String, lines: usize| {
            div()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .text_size(px(WIKI_TEXT_SIZE))
                .line_height(px(WIKI_LINE_HEIGHT))
                .line_clamp(lines)
                .child(text)
        };
        let mut measure = Measure::new(cx);
        let text = match picture {
            None => {
                let text = whole_sentences(&article.extract, |t| {
                    measure.lines(t, WIKI_CONTENT_WIDTH) <= WIKI_TEXT_LINES
                });
                paragraph(text.to_owned(), WIKI_TEXT_LINES)
            }
            Some((image, w, h)) => {
                // GPUI has no floats: the lines that fit beside the picture
                // are measured and laid out next to it, the rest below.
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a handful of lines"
                )]
                let beside = ((h / WIKI_LINE_HEIGHT).ceil() as usize).clamp(1, WIKI_TEXT_LINES - 1);
                let below = WIKI_TEXT_LINES - beside;
                let column = WIKI_CONTENT_WIDTH - w - WIKI_PICTURE_GAP;
                let text = whole_sentences(&article.extract, |t| {
                    let (_, tail) = measure.split(t, column, beside);
                    measure.lines(&tail, WIKI_CONTENT_WIDTH) <= below
                });
                let (head, tail) = measure.split(text, column, beside);
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_start()
                            .gap(px(WIKI_PICTURE_GAP))
                            .child(div().flex_1().min_w_0().child(paragraph(head, beside)))
                            .child(img(image).flex_none().w(px(w)).h(px(h)).rounded_sm()),
                    )
                    .when(!tail.is_empty(), |d| d.child(paragraph(tail, below)))
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .px(px(WIKI_PADDING))
            .pt_4()
            .pb_2()
            .child(
                div()
                    .w_full()
                    .text_size(px(22.))
                    .line_height(px(28.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .truncate()
                    .child(article.title.clone()),
            )
            .child(
                div()
                    .w_full()
                    .text_size(px(13.))
                    .text_color(theme::muted())
                    .truncate()
                    .child(
                        article
                            .description
                            .clone()
                            .unwrap_or_else(|| wiki::text().section.to_owned()),
                    ),
            )
            .child(rule())
            .child(text)
            // The Wikidata facts sit at the bottom, above the link, like
            // the facts of the clipboard history.
            .child(div().flex_1())
            .when(!article.facts.is_empty(), |d| {
                d.child(rule()).child(Self::render_facts(&article.facts))
            })
            .child(rule())
            .child(Self::render_open_article(article.url.clone()))
    }

    /// "Apri l'articolo completo", and the source with its licence.
    fn render_open_article(url: String) -> impl IntoElement {
        div()
            .id("wiki-open-article")
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .py_1()
            .cursor_pointer()
            .on_click(move |_, window, cx| {
                state::execute(Action::OpenUrl(url.clone()), cx);
                window.remove_window();
            })
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.))
                    .hover(|s| s.text_color(theme::accent()))
                    .child(wiki::text().open_article),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(10.))
                    .text_color(theme::muted())
                    .child(wiki::text().attribution),
            )
    }

    /// The Wikidata facts as Spotlight shows them: name on the left, value
    /// on the right, a thin line between rows.
    fn render_facts(facts: &[wiki::Fact]) -> impl IntoElement + use<> {
        let last = facts.len().saturating_sub(1);
        let rows = facts.iter().enumerate().map(|(i, fact)| {
            div()
                .w_full()
                .h(px(WIKI_FACT_HEIGHT))
                .flex()
                .items_center()
                .gap_4()
                .when(i < last, |d| d.border_b_1().border_color(theme::divider()))
                .child(
                    div()
                        .flex_none()
                        .max_w(px(170.))
                        .truncate()
                        .text_color(theme::muted())
                        .child(fact.label.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .justify_end()
                        .child(div().truncate().child(fact.value.clone())),
                )
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .text_size(px(12.5))
            .children(rows)
    }

    /// `day`: index of the day asked for ("meteo domani"), shown in the
    /// header instead of the current conditions and marked in the list.
    fn render_forecast(w: &Weather, day: Option<usize>) -> impl IntoElement {
        let now = w.now();
        let today = day.map_or_else(|| w.today(), |i| &w.days[i]);
        let (icon, code, temperature) = match day {
            Some(_) => (weather::icon(today.code, true), today.code, today.max),
            None => (
                weather::icon(now.code, now.is_day),
                now.code,
                now.temperature,
            ),
        };
        let title = match day {
            Some(_) => format!("{} · {}", w.place, today.label()),
            None => w.place.clone(),
        };
        let rain = today
            .precipitation
            .map(|p| i18n::fill(i18n::t().rain_chance, p));
        let header = div()
            .px_5()
            .pt_4()
            .pb_3()
            .flex()
            .items_center()
            .gap_3()
            .child(div().text_size(px(44.)).flex_none().child(icon))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(
                        div()
                            .text_size(px(19.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .truncate()
                            .child(title),
                    )
                    .child(div().truncate().child(weather::describe(code)))
                    .when_some(rain, |d, rain| d.child(div().truncate().child(rain)))
                    .child(div().child(i18n::fill2(
                        i18n::t().max_min,
                        weather::format_temperature(today.max),
                        weather::format_temperature(today.min),
                    ))),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(52.))
                    .font_weight(gpui::FontWeight::LIGHT)
                    .child(weather::format_temperature(temperature)),
            );
        // Today keeps "now" and the next hours.
        let hours = Self::render_hours(match day {
            Some(i) if i > 0 => &w.days[i].hours,
            _ => &w.hours,
        });
        let days = Self::render_days(w, day);
        let rule = || div().h(px(1.)).flex_none().mx_5().bg(theme::divider());
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(rule())
            .child(hours)
            .child(rule())
            .child(days)
            .child(
                div()
                    .px_5()
                    .pb_2()
                    .text_size(px(10.))
                    .text_color(theme::muted())
                    .child(weather::attribution()),
            )
    }

    fn render_hours(hours: &[weather::Hour]) -> impl IntoElement + use<> {
        div()
            .mx_3()
            .py_2()
            .flex()
            .children(hours.iter().map(|hour| {
                let is_now = hour.hour.is_none();
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(12.))
                            .when(is_now, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                            .when(!is_now, |d| d.text_color(theme::muted()))
                            .child(hour.label()),
                    )
                    .child(
                        div()
                            .text_size(px(20.))
                            .child(weather::icon(hour.code, hour.is_day)),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(weather::format_temperature(hour.temperature)),
                    )
            }))
    }

    /// Six days, today first; the 7th only when it is the one asked for.
    fn render_days(w: &Weather, selected: Option<usize>) -> impl IntoElement + use<> {
        let skip = usize::from(selected.is_some_and(|i| i >= 6));
        div()
            .flex_1()
            .px_5()
            .py_1()
            .flex()
            .flex_col()
            .text_size(px(14.))
            .children(
                w.days
                    .iter()
                    .enumerate()
                    .skip(skip)
                    .take(6)
                    .map(|(i, day)| {
                        div()
                            .h(px(28.))
                            .when(selected == Some(i), |d| {
                                d.font_weight(gpui::FontWeight::BOLD)
                                    .bg(theme::selected())
                                    .rounded_md()
                                    .mx(px(-6.))
                                    .px(px(6.))
                            })
                            .flex()
                            .items_center()
                            .child(div().flex_1().min_w_0().truncate().child(day.label()))
                            .child(
                                div()
                                    .w(px(30.))
                                    .flex_none()
                                    .text_size(px(17.))
                                    .child(weather::icon(day.code, true)),
                            )
                            .child(
                                div()
                                    .w(px(48.))
                                    .flex_none()
                                    .text_size(px(12.))
                                    .text_color(theme::accent())
                                    .child(
                                        day.precipitation
                                            .filter(|p| *p > 0)
                                            .map_or_else(String::new, |p| format!("{p}%")),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(40.))
                                    .flex_none()
                                    .flex()
                                    .justify_end()
                                    .child(weather::format_temperature(day.max)),
                            )
                            .child(
                                div()
                                    .w(px(40.))
                                    .flex_none()
                                    .flex()
                                    .justify_end()
                                    .text_color(theme::muted())
                                    .child(weather::format_temperature(day.min)),
                            )
                    }),
            )
    }

    /// Spotlight-style detail of a calculation, centred: the expression in
    /// muted type, a rule, then the result large and bold.
    fn render_calculation(item: &SearchItem) -> impl IntoElement {
        let chars = item.title.chars().count();
        let result_size = match chars {
            0..=14 => 44.,
            15..=20 => 36.,
            21..=28 => 28.,
            _ => 22.,
        };
        div()
            .w(px(theme::DETAIL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme::divider())
            .flex()
            .flex_col()
            .justify_center()
            .px_6()
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(20.))
                    .text_color(theme::muted())
                    .line_clamp(3)
                    .child(item.subtitle.clone()),
            )
            .child(
                div()
                    .w_full()
                    .h(px(1.))
                    .flex_none()
                    .my_4()
                    .bg(theme::divider()),
            )
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(result_size))
                    .font_weight(gpui::FontWeight::BOLD)
                    .line_clamp(3)
                    .child(item.title.clone()),
            )
    }

    /// Spotlight-style world clock: the clock face, the place, the time in
    /// large type and the day there, then how it compares with here.
    fn render_clock(answer: &Answer) -> impl IntoElement {
        let t = world_clock::text();
        let reading = &answer.reading;
        let here = Place::local().read_now();
        let mut rows: Vec<(SharedString, SharedString)> = Vec::new();
        if let Some(from) = &answer.from {
            // A conversion: where the time came from, then the zones.
            rows.push((from.place.clone().into(), from.time().into()));
            rows.push((from.zone_label().into(), SharedString::default()));
        } else if !reading.is_local {
            rows.push((reading.difference().into(), SharedString::default()));
        }
        rows.push((reading.zone_label().into(), SharedString::default()));
        if !reading.is_local && answer.from.is_none() {
            rows.push((
                t.here.into(),
                format!("{} · {}", here.time(), here.weekday_name()).into(),
            ));
        }
        let rows = rows.into_iter().map(|(label, value)| {
            div()
                .flex()
                .justify_between()
                .gap_3()
                .child(div().text_color(theme::text()).child(label))
                .child(div().text_color(theme::muted()).child(value))
        });
        div()
            .w(px(theme::DETAIL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme::divider())
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .px_6()
                    .gap_1()
                    .child(div().text_size(px(56.)).child(reading.face()))
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_center()
                            .line_clamp(2)
                            .child(reading.place.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(56.))
                            .font_weight(gpui::FontWeight::LIGHT)
                            .line_height(px(64.))
                            .child(reading.time()),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(theme::muted())
                            .child(format!("{} · {}", reading.day_label(), reading.date())),
                    ),
            )
            .child(div().h(px(1.)).flex_none().mx_5().bg(theme::divider()))
            .child(
                div()
                    .px_5()
                    .py_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .text_size(px(14.))
                    .children(rows),
            )
    }

    /// Spotlight-style detail of a conversion: the answer in large type,
    /// then the same quantity in other units or currencies.
    fn render_conversion(conversion: &Conversion) -> impl IntoElement {
        let others = conversion.others.iter().map(|(value, name)| {
            div()
                .flex()
                .items_baseline()
                .gap_3()
                .child(
                    div()
                        .w(px(150.))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .text_color(theme::text())
                        .child(value.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(theme::muted())
                        .child(name.clone()),
                )
        });
        div()
            .w(px(theme::DETAIL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme::divider())
            .flex()
            .flex_col()
            .child(
                div()
                    .px_5()
                    .py_5()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .size(px(64.))
                            .flex_none()
                            .rounded_full()
                            .bg(theme::icon_background())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(28.))
                            .child(conversion.category.glyph()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .text_color(theme::muted())
                                    .truncate()
                                    .child(conversion.from.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(26.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .line_height(px(34.))
                                    .child(conversion.result.clone()),
                            ),
                    ),
            )
            .child(div().h(px(1.)).flex_none().mx_5().bg(theme::divider()))
            .child(
                div()
                    .flex_1()
                    .px_5()
                    .py_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .text_size(px(15.))
                    .children(others),
            )
            .when_some(conversion.note.clone(), |d, note| {
                d.child(
                    div()
                        .px_5()
                        .pb_3()
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .child(note),
                )
            })
    }
}

/// Time left until the next minute starts on the wall clock (plus a little,
/// so the new minute has surely begun).
/// Shortest pause before Windows Search is asked, in milliseconds.
const CONTENT_DEBOUNCE_MS: u64 = 180;

fn until_next_minute() -> Duration {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let into_minute =
        Duration::from_millis(u64::try_from(since_epoch.as_millis() % 60_000).unwrap_or(0));
    Duration::from_secs(60).saturating_sub(into_minute) + Duration::from_millis(50)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a small positive pixel count"
)]
fn scaled_pixels(edge: f32, scale_factor: f32) -> u32 {
    (edge * scale_factor).round().max(16.) as u32
}

/// Wraps text in the Wikipedia panel's font, as GPUI will lay it out.
struct Measure(gpui::LineWrapperHandle);

impl Measure {
    fn new(cx: &App) -> Self {
        Self::sized(cx, WIKI_TEXT_SIZE)
    }

    /// Wraps text of `size` logical pixels.
    fn sized(cx: &App, size: f32) -> Self {
        Self(
            cx.text_system()
                .line_wrapper(gpui::font(theme::FONT_FAMILY), px(size)),
        )
    }

    /// Where `text` wraps at `width` logical pixels. A hair narrower than
    /// the real column, so GPUI never needs one line more than measured.
    fn boundaries(&mut self, text: &str, width: f32) -> Vec<usize> {
        let fragments = [gpui::LineFragment::text(text)];
        self.0
            .wrap_line(&fragments, px(width - 2.), gpui::IndentAdjustment::NoIndent)
            .map(|b| b.ix)
            .collect()
    }

    /// Lines `text` takes at `width`.
    fn lines(&mut self, text: &str, width: f32) -> usize {
        if text.is_empty() {
            0
        } else {
            self.boundaries(text, width).len() + 1
        }
    }

    /// `text` split after its first `lines` lines at `width`: the part
    /// beside a picture, and the rest (empty if it all fits).
    fn split(&mut self, text: &str, width: f32, lines: usize) -> (String, String) {
        match self.boundaries(text, width).get(lines - 1) {
            Some(&ix) if ix < text.len() => (
                text[..ix].trim_end().to_owned(),
                text[ix..].trim_start().to_owned(),
            ),
            _ => (text.to_owned(), String::new()),
        }
    }
}

/// The longest start of `text` made of whole sentences that `fits`, so the
/// panel never shows a sentence cut short; the first sentence alone when
/// not even that fits (it is then clamped with an ellipsis).
fn whole_sentences(text: &str, mut fits: impl FnMut(&str) -> bool) -> &str {
    let ends = sentence_ends(text);
    ends.iter()
        .rev()
        .map(|&end| &text[..end])
        .find(|start| fits(start))
        .or_else(|| ends.first().map(|&end| &text[..end]))
        .unwrap_or(text)
}

/// Byte offsets just after each sentence of `text`, the end included. A
/// full stop followed by a lower-case word (`Apple Inc. e`, `ca. 300`) does
/// not end a sentence.
fn sentence_ends(text: &str) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if !matches!(c, '.' | '!' | '?' | '…') {
            continue;
        }
        // Closing quotes and brackets belong to the sentence.
        let mut end = i + c.len_utf8();
        while let Some(&(j, q)) = chars.peek() {
            if !matches!(q, '"' | '»' | '”' | '’' | ')' | ']') {
                break;
            }
            end = j + q.len_utf8();
            chars.next();
        }
        let next = text[end..].trim_start();
        let starts_sentence = next
            .chars()
            .next()
            .is_none_or(|n| !n.is_lowercase() && !n.is_ascii_digit());
        if text[end..].starts_with(char::is_whitespace) && starts_sentence || next.is_empty() {
            ends.push(end);
        }
    }
    if ends.last() != Some(&text.trim_end().len()) {
        ends.push(text.trim_end().len());
    }
    ends
}

/// The grey detail after a row's name: only for answers, whose subtitle
/// is part of the answer ("12° · Sereno"); never a path.
fn row_detail(item: &SearchItem) -> Option<&str> {
    let answer = matches!(
        item.kind,
        ItemKind::Calculator
            | ItemKind::Weather
            | ItemKind::Flight
            | ItemKind::Stock
            | ItemKind::Place
            | ItemKind::Gif
            | ItemKind::Emoji
            | ItemKind::Clock
            | ItemKind::Knowledge
    );
    (answer && !item.subtitle.is_empty()).then_some(item.subtitle.as_str())
}

/// The colour a row stands for: a colour result, or a copied colour.
fn item_color(item: &SearchItem) -> Option<Color> {
    match (item.kind, &item.action) {
        (ItemKind::Calculator, _) if item.id == COLOR_ID => Color::parse(&item.title),
        (ItemKind::Clipboard, Action::PasteClip(_)) => Color::parse(&item.title),
        _ => None,
    }
}

/// A box filled with `color`, outlined so a colour close to the window's
/// own still shows its edge.
fn color_swatch(color: Color) -> gpui::Div {
    div()
        .border_1()
        .border_color(theme::divider())
        .bg(gpui::rgba(color.rgba_u32()))
}

/// Raycast-style colour preview: the colour itself with its hex, then its
/// notations (HEX, RGB, HSL, HSB, OKLCH); clicking one copies it.
fn render_color(color: Color) -> gpui::AnyElement {
    let rows = color
        .formats()
        .into_iter()
        .enumerate()
        .map(|(index, (label, value))| {
            let copied = value.clone();
            div()
                .id(("color-format", index))
                .h(px(32.))
                .flex_none()
                .px_2()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .border_t_1()
                .border_color(theme::divider())
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover()))
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                })
                .child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(theme::muted())
                        .child(label),
                )
                .child(div().min_w_0().text_size(px(13.)).truncate().child(value))
        });
    div()
        .w(px(theme::DETAIL_WIDTH))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(theme::divider())
        .flex()
        .flex_col()
        .px_5()
        .pt_5()
        .pb_3()
        .gap_4()
        .child(
            color_label(color_swatch(color), color)
                .h(px(150.))
                .flex_none()
                .rounded_lg(),
        )
        .child(div().flex().flex_col().children(rows))
        .into_any_element()
}

/// The hex of `color` written in the middle of `swatch`, dark or light
/// to stay readable on it.
fn color_label(swatch: gpui::Div, color: Color) -> gpui::Div {
    let ink = if color.is_light() {
        gpui::rgb(0x1c_1c1e)
    } else {
        gpui::rgb(0xff_ffff)
    };
    swatch
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(24.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(ink)
        .child(color.hex())
}

fn glyph_for(item: &SearchItem) -> SharedString {
    match item.kind {
        ItemKind::Calculator => "=".into(),
        ItemKind::Weather => "🌤️".into(),
        ItemKind::Flight => "✈️".into(),
        ItemKind::Stock => "📈".into(),
        ItemKind::Place => "📍".into(),
        ItemKind::Gif => "🎞️".into(),
        ItemKind::Emoji => "😀".into(),
        ItemKind::Clock => "🕐".into(),
        ItemKind::Timer => match &item.action {
            Action::Timers(
                lumen_core::TimerCommand::SetAlarm { .. }
                | lumen_core::TimerCommand::Open(lumen_core::timers::Tab::Alarm),
            ) => "⏰".into(),
            _ => "⏱️".into(),
        },
        ItemKind::Knowledge => "📖".into(),
        ItemKind::Definition => "📘".into(),
        ItemKind::Translation => "🌍".into(),
        ItemKind::Application => item.title.chars().next().map_or_else(
            || "?".into(),
            |c| c.to_uppercase().collect::<String>().into(),
        ),
        ItemKind::Game => "🎮".into(),
        ItemKind::Command if item.action == Action::System(SystemCommand::PickColor) => "🎨".into(),
        ItemKind::Command | ItemKind::Setting => "⚙".into(),
        ItemKind::Snippet => "📋".into(),
        ItemKind::Clipboard if item.subtitle.starts_with("clipimg:") => "🖼".into(),
        ItemKind::Clipboard if lumen_core::clipboard::is_link(&item.title) => "🔗".into(),
        ItemKind::Clipboard => "📃".into(),
        ItemKind::Note => "📝".into(),
        ItemKind::Folder => "📁".into(),
        ItemKind::File | ItemKind::Content => "📄".into(),
        ItemKind::Web => "🌐".into(),
        ItemKind::Quicklink => "🔗".into(),
    }
}

impl Launcher {
    /// Section headers and result rows, in order.
    fn render_rows(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        let mut index = 0;
        for section in &self.sections {
            rows.push(
                div()
                    .h(px(theme::SECTION_HEADER_HEIGHT))
                    // Never squeezed when the list is taller than the window:
                    // it scrolls instead.
                    .flex_none()
                    .px_5()
                    .flex()
                    .items_end()
                    .pb_1()
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child(section.title)
                    .with_animation(
                        SharedString::from(format!("section:{}", section.title)),
                        fade_in(),
                        Styled::opacity,
                    )
                    .into_any_element(),
            );
            for item in &section.items {
                // Keyed by the item, so a row already shown keeps its place
                // without fading again; only new results fade in.
                rows.push(
                    self.render_item(index, item, cx)
                        .with_animation(
                            SharedString::from(item.id.clone()),
                            fade_in(),
                            Styled::opacity,
                        )
                        .into_any_element(),
                );
                index += 1;
            }
        }
        rows
    }
}

impl Launcher {
    /// The keys in the footer: navigation and Esc on the left, the actions
    /// on the selected result on the right, named after what they do on
    /// that result: Enter copies an answer, Ctrl+Enter copies Wikipedia's
    /// introduction or shows a file in its folder, and is not listed when
    /// the result has no second action.
    fn footer_hints(&self) -> (SharedString, SharedString) {
        if self.clipboard {
            let (keys, actions) = split_footer(
                lumen_core::clipboard::text().footer,
                None,
                Secondary::Default,
            );
            return (keys.into(), actions.into());
        }
        if let Some(library) = self.library() {
            let (keys, actions) = split_footer(library.footer(), None, Secondary::Default);
            return (keys.into(), actions.into());
        }
        let m = i18n::t();
        let item = self.items.get(self.selected);
        if item.is_some_and(|i| i.id == COLOR_ID) {
            let hex = format!("{} HEX", m.action_copy);
            let rgb = format!("{} RGB", m.action_copy);
            let (keys, actions) = split_footer(m.footer, Some(&hex), Secondary::Label(&rgb));
            return (keys.into(), actions.into());
        }
        let primary = item.map(|item| match (item.kind, &item.action) {
            (ItemKind::Place, Action::OpenUrl(_)) => lumen_core::maps::text().open,
            _ => item.action_hint(),
        });
        let secondary = match item {
            None => Secondary::Default,
            Some(item) => match (item.kind, &item.secondary_action) {
                (ItemKind::Place, Some(_)) => {
                    Secondary::Label(lumen_core::maps::text().copy_address)
                }
                (ItemKind::Definition, Some(_)) => {
                    Secondary::Label(lumen_core::dictionary::text().copy)
                }
                (ItemKind::Knowledge, Some(_)) => Secondary::Label(wiki::text().copy_intro),
                (ItemKind::Calculator, Some(Action::CopyToClipboard(_))) => {
                    Secondary::Label(m.action_copy_number)
                }
                (_, Some(Action::CopyToClipboard(_))) => Secondary::Label(m.action_copy),
                (_, Some(_)) => Secondary::Default,
                (_, None) => Secondary::Hidden,
            },
        };
        let (keys, actions) = split_footer(m.footer, primary, secondary);
        (keys.into(), actions.into())
    }

    /// The tags before the query (folder, file type, date); clicking one
    /// removes it.
    fn render_tags(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let folder = self.folder.as_deref().map(|folder| {
            tag(
                "folder-tag",
                format!(
                    "📁 {}",
                    self.folder_name
                        .clone()
                        .unwrap_or_else(|| file_filter::folder_label(folder))
                ),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                let filter = this.filter.clone();
                this.set_tags(filter, None, cx);
            }))
            .into_any_element()
        });
        let filter = self.filter.as_ref().map(|filter| {
            tag("filter-tag", filter.label())
                .on_click(cx.listener(|this, _, _, cx| this.set_filter(None, cx)))
                .into_any_element()
        });
        let date = self.date.map(|date| {
            tag("date-tag", format!("📅 {}", date.label()))
                .on_click(cx.listener(|this, _, _, cx| this.set_date(None, cx)))
                .into_any_element()
        });
        let clipboard = self.clipboard.then(|| {
            tag("clipboard-tag", self.clipboard_tag())
                .on_click(cx.listener(|this, _, _, cx| this.close_clipboard(cx)))
                .into_any_element()
        });
        let library = self.library_tag().map(|label| {
            tag("library-tag", label)
                .on_click(cx.listener(|this, _, _, cx| this.close_library(cx)))
                .into_any_element()
        });
        let quicklink = self.render_quicklink_tag(cx);
        let translation = self.render_translate_tag(cx);
        let places = self.render_maps_tag(cx);
        let gifs = self.render_gifs_tag(cx);
        let emoji = self.render_emoji_tag(cx);
        clipboard
            .into_iter()
            .chain(library)
            .chain(quicklink)
            .chain(translation)
            .chain(places)
            .chain(gifs)
            .chain(emoji)
            .chain(folder)
            .chain(filter)
            .chain(date)
            .collect()
    }
}

/// Makes `area` drag the window (Windows' own move loop, through
/// `HTCAPTION`), except where an element on top of it blocks the mouse: the
/// text of the query, the tags.
/// Splits the footer text (in every language: navigation · Enter ·
/// Ctrl+Enter · Esc) into the keys that move around (navigation and Esc)
/// and the actions on the selected result, naming `copy` as the
/// Ctrl+Enter action when given.
/// What the footer says about <kbd>Ctrl</kbd>+<kbd>Enter</kbd>.
#[derive(Debug, Clone, Copy)]
enum Secondary<'a> {
    /// The translated default ("Show in folder").
    Default,
    /// This label instead.
    Label(&'a str),
    /// Nothing: the result has no second action.
    Hidden,
}

/// Splits the translated footer (`"↑↓ Navigate · ↵ Open · Ctrl+↵ Show in
/// folder · Esc Close"`) into the keys on the left and the actions on the
/// right, with the labels of the actions replaced by `primary` and
/// `secondary`.
fn split_footer(footer: &str, primary: Option<&str>, secondary: Secondary<'_>) -> (String, String) {
    let parts: Vec<String> = footer
        .split(" · ")
        .filter_map(|part| {
            if let Some((key, _)) = part.split_once("+↵ ") {
                return match secondary {
                    Secondary::Default => Some(part.to_owned()),
                    Secondary::Label(label) => Some(format!("{key}+↵ {label}")),
                    Secondary::Hidden => None,
                };
            }
            match (primary, part.strip_prefix("↵ ")) {
                (Some(label), Some(_)) => Some(format!("↵ {label}")),
                _ => Some(part.to_owned()),
            }
        })
        .collect();
    match parts.as_slice() {
        [nav, actions @ .., esc] => (format!("{nav} · {esc}"), actions.join(" · ")),
        _ => (parts.join(" · "), String::new()),
    }
}

fn drag_area(area: gpui::Div) -> gpui::Div {
    area.window_control_area(WindowControlArea::Drag)
        // Keeps the root, which is focusable, from taking the focus from the
        // query on a press that starts a drag.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

/// A tag of the search bar, with its ✕.
fn tag(id: &'static str, label: String) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        // A click removes the tag instead of dragging the window.
        .occlude()
        .flex_none()
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .py(px(3.))
        .rounded_md()
        .bg(theme::selected())
        .border_1()
        .border_color(theme::accent())
        .text_size(px(15.))
        .cursor_pointer()
        .child(label)
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child("✕"),
        )
}

/// A change of the window height in progress.
#[derive(Debug, Clone, Copy)]
struct HeightAnimation {
    from: f32,
    to: f32,
    started: Instant,
}

fn fade_in() -> Animation {
    Animation::new(FADE_IN).with_easing(ease_out_quint())
}

impl Launcher {
    /// The window height for this frame: moves towards
    /// [`Self::desired_height`] over [`RESIZE_DURATION`] (ease-out), asking
    /// for the next frame until it gets there. Collapsing to the search bar
    /// alone, and the first frame, are immediate.
    fn animated_height(&mut self, window: &mut Window, cx: &App) -> f32 {
        let target = self.desired_height();
        let Some(current) = self.applied_height else {
            return target;
        };
        if target <= theme::INPUT_HEIGHT || cx.reduce_motion() {
            self.resize = None;
            return target;
        }
        if self.resize.is_none_or(|r| (r.to - target).abs() >= 0.5) {
            if (current - target).abs() < 1. {
                self.resize = None;
                return target;
            }
            self.resize = Some(HeightAnimation {
                from: current,
                to: target,
                started: Instant::now(),
            });
        }
        let Some(resize) = self.resize else {
            return target;
        };
        let t = (resize.started.elapsed().as_secs_f32() / RESIZE_DURATION.as_secs_f32()).min(1.);
        if t >= 1. {
            self.resize = None;
            return target;
        }
        window.request_animation_frame();
        // Ease-out cubic: fast at first, settling gently.
        let eased = 1. - (1. - t).powi(3);
        (resize.from + (resize.to - resize.from) * eased).round()
    }
}

impl Launcher {
    /// The footer: keys and status on the left, actions on the right.
    /// The footer's keys, actions and status: the grid's own while one is
    /// shown.
    fn footer_parts(
        &self,
        status: Option<SharedString>,
    ) -> (SharedString, SharedString, Option<SharedString>) {
        if self.gifs.tagged {
            self.gifs_footer()
        } else if self.emoji.tagged {
            self.emoji_footer()
        } else {
            let (keys, actions) = self.footer_hints();
            (keys, actions, status)
        }
    }

    /// The GIF or emoji grid, shown instead of the list while its tag is set.
    fn render_grid(&self, cx: &mut Context<'_, Self>) -> Option<gpui::AnyElement> {
        if self.gifs.tagged {
            Some(self.render_gif_grid(cx))
        } else if self.emoji.tagged {
            Some(self.render_emoji_grid(cx))
        } else {
            None
        }
    }

    fn render_footer(
        keys: SharedString,
        actions: SharedString,
        status: Option<SharedString>,
    ) -> impl IntoElement {
        drag_area(div())
            .h(px(theme::FOOTER_HEIGHT))
            .flex_none()
            .px_5()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .border_t_1()
            .border_color(theme::divider())
            .text_size(px(11.))
            .text_color(theme::muted())
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(div().flex_none().child(keys))
                    // Only while something is loading or failed.
                    .when_some(status, |d, status| {
                        d.child(div().min_w_0().truncate().child(status))
                    }),
            )
            .child(div().flex_none().child(actions))
    }
}

impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.scale_factor = window.scale_factor();
        self.icon_pixels = scaled_pixels(theme::ICON_SIZE, self.scale_factor);
        let height = self.animated_height(window, cx);
        if self.applied_height != Some(height) {
            self.applied_height = Some(height);
            window.resize(size(px(theme::WINDOW_WIDTH), px(height)));
        }

        let rows = self.render_rows(cx);
        let show_results = self.has_search();
        let status = Self::status_text(cx);

        let root = div()
            .key_context(CONTEXT)
            .track_focus(&self.settings_focus)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::on_tab))
            .on_action(cx.listener(Self::on_back_tab))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::on_confirm))
            .on_action(cx.listener(Self::on_confirm_secondary))
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(Self::decrease))
            .on_action(cx.listener(Self::increase))
            .on_action(cx.listener(Self::delete_item))
            .on_action(cx.listener(|this, _: &TogglePin, _, cx| {
                if this.clipboard {
                    this.toggle_pin(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CycleFilter, _, cx| {
                if this.clipboard {
                    this.cycle_clip_filter(cx);
                }
            }))
            .on_action(cx.listener(Self::on_new_item))
            .on_action(cx.listener(Self::on_edit_item))
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(theme::background())
            .font_family(theme::FONT_FAMILY)
            .text_color(theme::text());
        if self.is_in_snippets() {
            return root.child(self.render_snippets(window, cx));
        }
        if self.is_in_settings() {
            return root.child(self.render_settings(cx));
        }
        let (keys, actions, status) = self.footer_parts(status);
        let grid = self.render_grid(cx);
        let grid_shown = grid.is_some();
        root.child(
            drag_area(div())
                .h(px(theme::INPUT_HEIGHT))
                .flex_none()
                .px_5()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .text_size(px(20.))
                        .text_color(theme::muted())
                        .child("🔍"),
                )
                .children(self.render_tags(cx))
                .child(div().flex_1().min_w_0().child(self.input.clone())),
        )
        .when(show_results, |d| {
            d.child(div().h(px(1.)).flex_none().bg(theme::divider()))
                .when_some(grid, |d, grid| {
                    d.child(div().flex_1().min_h_0().flex().child(grid))
                })
                .when(!grid_shown, |d| {
                    d.child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .child(
                                div()
                                    .id("results")
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .py(px(theme::LIST_PADDING))
                                    .flex()
                                    .flex_col()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .children(rows),
                            )
                            .when_some(self.render_side_panel(cx), ParentElement::child),
                    )
                })
                .child(Self::render_footer(keys, actions, status))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOBS: &str = "Steven Paul Jobs è stato un imprenditore. È stato il fondatore di Apple Inc. e ne è stato amministratore delegato. Ha fondato anche NeXT (1985).";

    #[test]
    fn footer_puts_actions_on_the_right() {
        let footer = "↑↓ Naviga · ↵ Apri · Ctrl+↵ Mostra nella cartella · Esc Chiudi";
        assert_eq!(
            split_footer(footer, None, Secondary::Default),
            (
                "↑↓ Naviga · Esc Chiudi".to_owned(),
                "↵ Apri · Ctrl+↵ Mostra nella cartella".to_owned()
            )
        );
        assert_eq!(
            split_footer(footer, None, Secondary::Label("Copia la definizione")).1,
            "↵ Apri · Ctrl+↵ Copia la definizione"
        );
        assert_eq!(
            split_footer(footer, Some("Copia"), Secondary::Hidden),
            ("↑↓ Naviga · Esc Chiudi".to_owned(), "↵ Copia".to_owned())
        );
        // The split relies on every language listing the four keys.
        for lang in i18n::Lang::ALL {
            assert_eq!(lang.messages().footer.split(" · ").count(), 4);
        }
    }

    #[test]
    fn sentence_ends_skip_abbreviations() {
        let ends: Vec<&str> = sentence_ends(JOBS).iter().map(|&e| &JOBS[..e]).collect();
        assert_eq!(ends.len(), 3);
        assert!(ends[0].ends_with("imprenditore."));
        assert!(ends[1].ends_with("amministratore delegato."));
        assert_eq!(ends[2], JOBS);
        let quoted = "Disse «basta.» Poi uscì.";
        let ends: Vec<&str> = sentence_ends(quoted)
            .iter()
            .map(|&e| &quoted[..e])
            .collect();
        assert_eq!(ends, ["Disse «basta.»", quoted]);
    }

    #[test]
    fn keeps_whole_sentences_that_fit() {
        assert_eq!(whole_sentences(JOBS, |_| true), JOBS);
        assert_eq!(
            whole_sentences(JOBS, |t| t.len() < 120),
            "Steven Paul Jobs è stato un imprenditore. È stato il fondatore di Apple Inc. e ne è stato amministratore delegato."
        );
        assert_eq!(
            whole_sentences(JOBS, |_| false),
            "Steven Paul Jobs è stato un imprenditore."
        );
    }
}
