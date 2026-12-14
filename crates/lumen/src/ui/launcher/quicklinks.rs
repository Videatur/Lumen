//! Quicklinks in the search bar, like Raycast's: `google` + <kbd>Tab</kbd>
//! turns the keyword into a tag, then what is typed is searched on the
//! site with <kbd>Enter</kbd>, in the default browser. <kbd>Backspace</kbd>
//! on an empty query or <kbd>Esc</kbd> removes the tag.

use gpui::{Context, SharedString, prelude::*};
use lumen_core::providers::quicklink_search_row;
use lumen_core::quicklinks::{self, Link};
use lumen_core::sections::Section;
use lumen_core::{ItemKind, i18n};

use super::{Launcher, tag};
use crate::state::AppState;

impl Launcher {
    /// <kbd>Tab</kbd> on a keyword (`google`, `google gatti`) or on a
    /// selected quicklink row: the quicklink becomes the tag and the rest
    /// of the text stays. Returns whether it did.
    pub(super) fn quicklink_tab(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if self.quicklink.is_some() || self.is_folder_search() {
            return false;
        }
        let links = cx.global::<AppState>().engine.quicklinks();
        let found = links
            .split(&self.query)
            .filter(|(link, _)| link.takes_query())
            .map(|(link, rest)| (link.clone(), rest.to_owned()))
            .or_else(|| {
                let item = self
                    .items
                    .get(self.selected)
                    .filter(|i| i.kind == ItemKind::Quicklink)?;
                let link = links.by_row_id(&item.id).filter(|l| l.takes_query())?;
                Some((link.clone(), String::new()))
            });
        let Some((link, rest)) = found else {
            return false;
        };
        self.set_quicklink(Some(link), rest, cx);
        true
    }

    /// Sets or removes the quicklink tag; `text` becomes the query.
    fn set_quicklink(&mut self, link: Option<Link>, text: String, cx: &mut Context<'_, Self>) {
        let placeholder: SharedString = link.as_ref().map_or_else(
            || i18n::t().placeholder.into(),
            |link| i18n::fill(quicklinks::text().placeholder, &link.name).into(),
        );
        let entering = link.is_some();
        self.quicklink = link;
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

    /// Removes the quicklink tag, keeping the text typed.
    pub(super) fn clear_quicklink(&mut self, cx: &mut Context<'_, Self>) {
        if self.quicklink.is_some() {
            let text = self.query.clone();
            self.set_quicklink(None, text, cx);
        }
    }

    /// The only row while a quicklink is the tag: the search of the query
    /// on its site (the site itself without text).
    pub(super) fn show_quicklink(&mut self, cx: &mut Context<'_, Self>) {
        let Some(link) = &self.quicklink else {
            return;
        };
        self.fast_items.clear();
        self.file_items.clear();
        self.content_items.clear();
        self.conversion = None;
        self.clocks.clear();
        let row = quicklink_search_row(link, &self.query);
        self.sections = vec![Section {
            title: quicklinks::text().section,
            items: vec![row.clone()],
        }];
        self.items = vec![row];
        self.selected = 0;
        self.input
            .update(cx, |input, cx| input.set_suffix(None, cx));
        cx.notify();
    }

    /// `google` → `Tab: cerca su Google` after the text.
    pub(super) fn quicklink_hint(&self, cx: &Context<'_, Self>) -> Option<SharedString> {
        if self.quicklink.is_some() || self.is_folder_search() {
            return None;
        }
        let links = cx.global::<AppState>().engine.quicklinks();
        let (link, _) = links.split(&self.query).filter(|(l, _)| l.takes_query())?;
        Some(i18n::fill(quicklinks::text().tab_hint, &link.name).into())
    }

    /// The tag before the query; clicking it removes it.
    pub(super) fn render_quicklink_tag(
        &self,
        cx: &mut Context<'_, Self>,
    ) -> Option<gpui::AnyElement> {
        let link = self.quicklink.as_ref()?;
        Some(
            tag("quicklink-tag", format!("🔗 {}", link.name))
                .on_click(cx.listener(|this, _, _, cx| this.clear_quicklink(cx)))
                .into_any_element(),
        )
    }
}
