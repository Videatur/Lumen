//! Saved notes and the entries that create or open them.

use super::Provider;
use crate::item::NoteCommand;
use crate::matcher::{self, Query};
use crate::notes::{self, NoteStore};
use crate::{Action, ItemKind, SearchItem};

/// Saved notes, found by title (or by their text: Enter opens them in the
/// notes window), and "Create a note" and "Open notes", found by their
/// name and keywords in the active language and in English.
#[derive(Debug, Clone)]
pub struct NotesProvider {
    store: NoteStore,
    /// The saved notes are searched (the result category is on).
    saved: bool,
}

impl NotesProvider {
    /// With `saved` off only "Create a note" and "Open notes" are found.
    pub fn new(store: NoteStore, saved: bool) -> Self {
        Self { store, saved }
    }
}

impl Provider for NotesProvider {
    fn name(&self) -> &'static str {
        "notes"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let text = notes::text();
        if self.saved {
            for (note, score) in self.store.search(query) {
                out.push(SearchItem {
                    id: note.result_id(),
                    title: note.display_title(),
                    subtitle: note.excerpt(),
                    kind: ItemKind::Note,
                    action: Action::OpenNote(note.id.clone()),
                    secondary_action: None,
                    score,
                });
            }
        }
        let entries = [
            (NoteCommand::Create, text.create_subtitle),
            (NoteCommand::Open, text.open_subtitle),
        ];
        for (command, subtitle) in entries {
            let candidates = notes::keyword_texts().flat_map(|t| {
                let text = command.text(t);
                std::iter::once(text.title).chain(text.keywords.iter().copied())
            });
            let Some(score) = matcher::best_score(query, candidates) else {
                continue;
            };
            out.push(SearchItem {
                id: format!("notes:{}", command.id()),
                title: command.title().to_owned(),
                subtitle: subtitle.to_owned(),
                kind: ItemKind::Command,
                action: Action::Notes(command),
                secondary_action: None,
                score,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn search(store: &NoteStore, text: &str) -> Vec<SearchItem> {
        let mut out = Vec::new();
        NotesProvider::new(store.clone(), true).search(&Query::parse(text).unwrap(), &mut out);
        out
    }

    #[test]
    fn create_is_found_like_snippets() {
        let _it = scoped(Lang::It);
        let store = NoteStore::default();
        for text in ["crea un", "crea una", "nota", "nuova nota", "create note"] {
            assert!(
                search(&store, text)
                    .iter()
                    .any(|i| i.action == Action::Notes(NoteCommand::Create)),
                "{text}"
            );
        }
        assert!(
            search(&store, "note")
                .iter()
                .any(|i| i.action == Action::Notes(NoteCommand::Open))
        );
    }

    #[test]
    fn notes_open_by_id() {
        let _it = scoped(Lang::It);
        let store = NoteStore::default();
        let note = store.create(1);
        store.set_text(&note.id, "# Spesa\nlatte", 2);
        let found = search(&store, "spesa");
        let row = found.iter().find(|i| i.kind == ItemKind::Note).unwrap();
        assert_eq!(row.title, "Spesa");
        assert_eq!(row.subtitle, "latte");
        assert_eq!(row.action, Action::OpenNote(note.id));
        let mut out = Vec::new();
        NotesProvider::new(store, false).search(&Query::parse("spesa").unwrap(), &mut out);
        assert!(out.is_empty());
    }
}
