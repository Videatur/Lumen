//! Groups ranked results into the sections shown by the launcher.

use crate::file_filter::FileKind;
use crate::{Action, ItemKind, SearchItem, i18n};

/// A titled group of results in the launcher ("Applications", "Files").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: &'static str,
    pub items: Vec<SearchItem>,
}

/// Builds the visible sections from already-ranked items (as returned by
/// the engine, possibly concatenated with file results).
///
/// Layout, like Spotlight: the calculator result or the Wikipedia article
/// if any, otherwise a
/// "top hit" (the best application, command, folder or file), then one
/// section per [`ItemKind`] in declaration order. Media files leave "File"
/// for their own sections (Images, Videos, Music), chosen by extension.
pub fn build_sections(mut items: Vec<SearchItem>) -> Vec<Section> {
    items.sort_by_key(|item| std::cmp::Reverse(item.score));
    let mut sections = Vec::new();

    // A calculation or a Wikipedia article is the answer itself, under its
    // own heading ("Wikipedia", like Spotlight): no other top hit then.
    let has_answer = items.iter().any(|i| {
        matches!(
            i.kind,
            ItemKind::Calculator
                | ItemKind::Knowledge
                | ItemKind::Definition
                | ItemKind::Translation
        )
    });
    if !has_answer
        && let Some((pos, _)) = items
            .iter()
            .enumerate()
            .filter(|(_, i)| !matches!(i.kind, ItemKind::Calculator | ItemKind::Web))
            .max_by_key(|&(pos, i)| (top_hit_score(i), std::cmp::Reverse(pos)))
    {
        sections.push(Section {
            title: i18n::t().top_hit,
            items: vec![items.remove(pos)],
        });
    }

    let kinds = [
        ItemKind::Calculator,
        ItemKind::Knowledge,
        ItemKind::Definition,
        ItemKind::Translation,
        ItemKind::Flight,
        ItemKind::Stock,
        ItemKind::Place,
        ItemKind::Gif,
        ItemKind::Emoji,
        ItemKind::Clock,
        ItemKind::Application,
        ItemKind::Game,
        ItemKind::Command,
        ItemKind::Setting,
        ItemKind::Quicklink,
        ItemKind::Snippet,
        ItemKind::Folder,
        ItemKind::File,
        ItemKind::Content,
        ItemKind::Web,
    ];
    for kind in kinds {
        let (matching, rest): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| i.kind == kind);
        items = rest;
        if kind == ItemKind::File {
            push_file_sections(&mut sections, matching);
        } else if !matching.is_empty() {
            sections.push(Section {
                title: kind.section_title(),
                items: matching,
            });
        }
    }
    sections
}

/// File kinds that get a section of their own, in display order after "File".
const MEDIA_KINDS: [FileKind; 3] = [FileKind::Images, FileKind::Videos, FileKind::Audio];

/// Pushes "File", then one section per media kind, keeping the ranking.
fn push_file_sections(sections: &mut Vec<Section>, files: Vec<SearchItem>) {
    let mut other = Vec::new();
    let mut media: [Vec<SearchItem>; MEDIA_KINDS.len()] = Default::default();
    for item in files {
        match media_index(&item) {
            Some(i) => media[i].push(item),
            None => other.push(item),
        }
    }
    let groups = std::iter::once((ItemKind::File.section_title(), other))
        .chain(MEDIA_KINDS.iter().map(|k| k.label()).zip(media));
    for (title, items) in groups {
        if !items.is_empty() {
            sections.push(Section { title, items });
        }
    }
}

/// Index in [`MEDIA_KINDS`] of the file's kind, from its extension.
fn media_index(item: &SearchItem) -> Option<usize> {
    let Action::OpenPath(path) = &item.action else {
        return None;
    };
    let ext = path.extension()?.to_str()?;
    if ext.len() > 5 {
        return None;
    }
    let mut buf = [0u8; 5];
    let lower = &mut buf[..ext.len()];
    lower.copy_from_slice(ext.as_bytes());
    lower.make_ascii_lowercase();
    let lower = std::str::from_utf8(lower).ok()?;
    MEDIA_KINDS
        .iter()
        .position(|k| k.extensions().contains(&lower))
}

/// How much an app or command is preferred over a file or folder named
/// just as well, as on Spotlight. Below the gap between two match classes
/// (exact, prefix, word: 100 apart), so a file whose name matches clearly
/// better keeps the top hit, and below the frecency cap, so a folder the
/// user opens often can still take it.
const TOP_HIT_APP_PREFERENCE: u32 = 50;

/// Files in the user's folders get a location bonus from the index, which
/// apps have no equivalent of: for the top hit, apps and commands get the
/// same bonus back, so they compete with files on the name, plus a small
/// preference.
const TOP_HIT_APP_BONUS: u32 = crate::file_index::USER_BONUS + TOP_HIT_APP_PREFERENCE;

fn top_hit_score(item: &SearchItem) -> u32 {
    match item.kind {
        ItemKind::Application | ItemKind::Game | ItemKind::Command => {
            item.score.saturating_add(TOP_HIT_APP_BONUS)
        }
        // Like a file in the user's folders: an app named as well still wins.
        ItemKind::Setting => item.score.saturating_add(crate::file_index::USER_BONUS),
        _ => item.score,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action;
    use crate::i18n::{Lang, scoped};

    fn item(title: &str, kind: ItemKind, score: u32) -> SearchItem {
        SearchItem {
            id: title.to_owned(),
            title: title.to_owned(),
            subtitle: String::new(),
            kind,
            action: Action::OpenUrl(String::new()),
            secondary_action: None,
            score,
        }
    }

    #[test]
    fn top_hit_then_kinds() {
        let _it = scoped(Lang::It);
        let sections = build_sections(vec![
            item("web", ItemKind::Web, 0),
            item("file", ItemKind::File, 80),
            item("app", ItemKind::Application, 50),
            item("cmd", ItemKind::Command, 120),
        ]);
        let titles: Vec<_> = sections.iter().map(|s| s.title).collect();
        assert_eq!(titles, ["Miglior risultato", "Applicazioni", "File", "Web"]);
        assert_eq!(sections[0].items[0].title, "cmd");
    }

    #[test]
    fn an_app_named_like_the_query_beats_a_folder_for_the_top_hit() {
        let sections = build_sections(vec![
            item("Steam folder", ItemKind::Folder, 1_100),
            item("Steam", ItemKind::Application, 998),
        ]);
        assert_eq!(sections[0].items[0].title, "Steam");
        assert_eq!(sections[1].items[0].title, "Steam folder");
    }

    /// Name score of `title` for `query`, as every provider computes it.
    fn name_score(query: &str, title: &str) -> u32 {
        crate::matcher::score(&crate::matcher::Query::parse(query).unwrap(), title).unwrap()
    }

    /// A folder in the user's Documents, scored as the file index does:
    /// name, user location bonus, depth penalty.
    fn documents_folder(query: &str, name: &str) -> SearchItem {
        let depth = 4;
        let score = name_score(query, name) + crate::file_index::USER_BONUS - 4 * depth;
        item(name, ItemKind::Folder, score)
    }

    fn top_hit(items: Vec<SearchItem>) -> String {
        build_sections(items)
            .swap_remove(0)
            .items
            .swap_remove(0)
            .title
    }

    #[test]
    fn an_app_beats_a_user_folder_named_just_as_well() {
        // "visual st": the app "Visual Studio" against the folder
        // "Documents\Visual Studio 18", both prefix matches.
        let q = "visual st";
        let hit = top_hit(vec![
            documents_folder(q, "Visual Studio 18"),
            item(
                "Visual Studio",
                ItemKind::Application,
                name_score(q, "Visual Studio"),
            ),
            item(
                "Visual Studio Installer",
                ItemKind::Application,
                name_score(q, "Visual Studio Installer"),
            ),
        ]);
        assert_eq!(hit, "Visual Studio");
    }

    #[test]
    fn a_user_folder_named_exactly_beats_an_app_containing_the_word() {
        let q = "docs";
        let hit = top_hit(vec![
            item(
                "Google Docs",
                ItemKind::Application,
                name_score(q, "Google Docs"),
            ),
            documents_folder(q, "Docs"),
        ]);
        assert_eq!(hit, "Docs");
    }

    #[test]
    fn a_folder_used_often_can_still_take_the_top_hit() {
        let q = "visual st";
        let mut folder = documents_folder(q, "Visual Studio 18");
        folder.score += 120; // the frecency cap
        let hit = top_hit(vec![
            folder,
            item(
                "Visual Studio",
                ItemKind::Application,
                name_score(q, "Visual Studio"),
            ),
        ]);
        assert_eq!(hit, "Visual Studio 18");
    }

    fn file(path: &str, score: u32) -> SearchItem {
        SearchItem {
            action: Action::OpenPath(path.into()),
            ..item(path, ItemKind::File, score)
        }
    }

    #[test]
    fn media_files_get_their_own_sections() {
        let _it = scoped(Lang::It);
        let sections = build_sections(vec![
            item("app", ItemKind::Application, 5_000),
            file(r"C:\a\song.MP3", 40),
            file(r"C:\a\photo.jpg", 60),
            file(r"C:\a\notes.txt", 50),
            file(r"C:\a\clip.mkv", 30),
            file(r"C:\a\pic.PNG", 70),
            file(r"C:\a\Makefile", 20),
        ]);
        let titles: Vec<_> = sections.iter().map(|s| s.title).collect();
        assert_eq!(
            titles,
            ["Miglior risultato", "File", "Immagini", "Video", "Musica"]
        );
        let names = |i: usize| -> Vec<_> {
            sections[i]
                .items
                .iter()
                .map(|it| it.title.as_str())
                .collect()
        };
        assert_eq!(names(1), [r"C:\a\notes.txt", r"C:\a\Makefile"]);
        assert_eq!(names(2), [r"C:\a\pic.PNG", r"C:\a\photo.jpg"]);
    }

    #[test]
    fn calculator_replaces_top_hit() {
        let _it = scoped(Lang::It);
        let sections = build_sections(vec![
            item("app", ItemKind::Application, 50),
            item("4", ItemKind::Calculator, 10_000),
        ]);
        assert_eq!(sections[0].title, "Calcolatrice");
        assert_eq!(sections[1].title, "Applicazioni");
    }

    #[test]
    fn wikipedia_has_its_own_section_first() {
        let _it = scoped(Lang::It);
        let wiki = SearchItem {
            id: "wiki".into(),
            title: "Steve Jobs".into(),
            subtitle: String::new(),
            kind: ItemKind::Knowledge,
            action: Action::OpenUrl("https://it.wikipedia.org/wiki/Steve_Jobs".into()),
            secondary_action: None,
            score: 10_000,
        };
        let app = SearchItem {
            kind: ItemKind::Application,
            id: "app".into(),
            score: 20_000,
            ..wiki.clone()
        };
        let sections = build_sections(vec![app, wiki]);
        assert_eq!(sections[0].title, "Wikipedia");
        assert_eq!(sections[0].items[0].kind, ItemKind::Knowledge);
        assert_eq!(sections[1].items[0].kind, ItemKind::Application);
    }
}
