//! The Spotlight-style preview of the selected result: a large icon, the
//! name, the kind and a few facts (size, dates, location, version).

use std::fmt;
use std::path::{Path, PathBuf};

use crate::convert::format_number;
use crate::util::is_remote_path;
use crate::{Action, ItemKind, SearchItem, i18n};

/// A local date and time, already converted to the user's time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

impl fmt::Display for LocalTime {
    /// `12/12/2026 10:23`, the Italian order.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&i18n::format_datetime(
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
        ))
    }
}

/// Facts about a file or folder read from the file system.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileDetails {
    /// Localized type, e.g. "Documento PDF" or "Cartella di file".
    pub type_name: Option<String>,
    /// Bytes; `None` for folders.
    pub size: Option<u64>,
    pub created: Option<LocalTime>,
    pub modified: Option<LocalTime>,
    /// File version of executables, e.g. "1.95.3.0".
    pub version: Option<String>,
    /// Target of a shortcut (`.lnk`), whose facts the others describe.
    pub target: Option<PathBuf>,
}

/// What the preview panel shows for one result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub title: String,
    /// The kind of item, under the title ("Applicazione", "Documento PDF").
    pub subtitle: String,
    /// (label, value) rows.
    pub rows: Vec<(&'static str, String)>,
}

impl SearchItem {
    /// The file or folder the item stands for, whose details are worth
    /// reading: documents and folders, and applications that have a path.
    pub fn preview_path(&self) -> Option<&Path> {
        match (&self.action, &self.secondary_action) {
            (Action::OpenPath(path), _)
            | (Action::LaunchApp { .. }, Some(Action::RevealPath(path))) => {
                (!is_remote_path(&path.to_string_lossy())).then_some(path.as_path())
            }
            _ => None,
        }
    }

    /// Shell parsing name of the large picture in the preview: the
    /// thumbnail of a file (pictures, videos, PDF...) or an app's icon.
    pub fn preview_source(&self) -> Option<String> {
        match &self.action {
            Action::LaunchApp { .. } | Action::LaunchGame { .. } => self.icon_source(),
            Action::OpenPath(path) => {
                let path = path.display().to_string();
                (!is_remote_path(&path)).then_some(path)
            }
            _ => None,
        }
    }
}

/// Builds the preview of `item`; `details` arrive later from the file
/// system (the panel is first shown without them).
pub fn build(item: &SearchItem, details: Option<&FileDetails>) -> Preview {
    let m = i18n::t();
    let mut rows = Vec::new();
    let type_name = details.and_then(|d| d.type_name.clone());
    let subtitle = match item.kind {
        ItemKind::Application => {
            if item.preview_path().is_some() {
                m.application.to_owned()
            } else {
                m.store_app.to_owned()
            }
        }
        // The launcher it was installed with.
        ItemKind::Game => item.subtitle.clone(),
        ItemKind::Folder => type_name.unwrap_or_else(|| m.folder.to_owned()),
        ItemKind::File | ItemKind::Content => type_name.unwrap_or_else(|| m.file.to_owned()),
        ItemKind::Command => m.system_command.to_owned(),
        ItemKind::Setting => m.system_settings.subtitle.to_owned(),
        ItemKind::Snippet => m.snippets.section.to_owned(),
        ItemKind::Note => crate::notes::text().section.to_owned(),
        ItemKind::Clipboard => crate::clipboard::text().section.to_owned(),
        ItemKind::Web => m.open_address.to_owned(),
        ItemKind::Quicklink => crate::quicklinks::text().section.to_owned(),
        ItemKind::Calculator => m.section_calculator.to_owned(),
        ItemKind::Weather => m.section_weather.to_owned(),
        ItemKind::Flight => crate::flight::text().section.to_owned(),
        ItemKind::Stock => crate::stocks::text().section.to_owned(),
        ItemKind::Place => crate::maps::text().section.to_owned(),
        ItemKind::Gif => crate::gifs::SECTION.to_owned(),
        ItemKind::Emoji => crate::emoji::SECTION.to_owned(),
        ItemKind::Clock => crate::world_clock::text().section.to_owned(),
        ItemKind::Timer => crate::timers::text().section.to_owned(),
        ItemKind::Knowledge => crate::wiki::text().section.to_owned(),
        ItemKind::Definition => crate::dictionary::text().section.to_owned(),
        ItemKind::Translation => crate::translate::text().section.to_owned(),
    };
    if let Some(d) = details {
        if let Some(version) = &d.version {
            rows.push((m.label_version, version.clone()));
        }
        if let Some(size) = d.size {
            rows.push((m.label_size, format_size(size)));
        }
        if let Some(created) = d.created {
            rows.push((m.label_created, created.to_string()));
        }
        if let Some(modified) = d.modified {
            rows.push((m.label_modified, modified.to_string()));
        }
    }
    match item.kind {
        ItemKind::Application | ItemKind::Folder | ItemKind::File | ItemKind::Content => {
            if let Some(location) = item.preview_path().and_then(Path::parent) {
                rows.push((m.label_location, location.display().to_string()));
            }
        }
        ItemKind::Command
        | ItemKind::Snippet
        | ItemKind::Note
        | ItemKind::Web
        | ItemKind::Quicklink
        | ItemKind::Calculator
        | ItemKind::Weather
        | ItemKind::Flight
        | ItemKind::Stock
        | ItemKind::Place
        | ItemKind::Gif
        | ItemKind::Emoji
        | ItemKind::Clock
        | ItemKind::Timer
        | ItemKind::Knowledge
        | ItemKind::Definition
        | ItemKind::Translation => {
            if !item.subtitle.is_empty() {
                rows.push((m.label_details, item.subtitle.clone()));
            }
        }
        // The page and keywords come from the index: see [`setting_rows`].
        // The clipboard history has a panel of its own.
        ItemKind::Setting | ItemKind::Clipboard => {}
        ItemKind::Game => {
            if let Some(Action::RevealPath(dir)) = &item.secondary_action {
                rows.push((m.label_location, dir.display().to_string()));
            }
        }
    }
    if let Some(target) = details.and_then(|d| d.target.as_ref()) {
        rows.push((m.label_target, target.display().to_string()));
    }
    Preview {
        title: item.title.clone(),
        subtitle,
        rows,
    }
}

/// `532 byte`, `21,5 KB`, `1,2 GB` (powers of 1024, like Explorer).
/// Keywords shown in the preview of a setting.
const PREVIEW_KEYWORDS: usize = 6;

/// The preview facts of a Windows setting: the page it is on and a few
/// of its keywords.
pub fn setting_rows(entry: &crate::system_settings::SettingEntry) -> Vec<(&'static str, String)> {
    let text = &i18n::t().system_settings;
    let mut rows = Vec::new();
    if let Some(page) = &entry.page {
        rows.push((text.page, page.clone()));
    }
    if !entry.keywords.is_empty() {
        let keywords: Vec<&str> = entry
            .keywords
            .iter()
            .take(PREVIEW_KEYWORDS)
            .map(String::as_str)
            .collect();
        rows.push((text.keywords, keywords.join(", ")));
    }
    rows
}

/// A file size for people (`1.2 MB`, binary multiples), with the
/// locale's decimal separator.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} {}", i18n::t().bytes);
    }
    #[allow(clippy::cast_precision_loss, reason = "display only")]
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let rounded = if value >= 100.0 {
        value.round()
    } else {
        (value * 10.0).round() / 10.0
    };
    format!("{} {}", format_number(rounded), UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn item(kind: ItemKind, action: Action, secondary: Option<Action>) -> SearchItem {
        SearchItem {
            id: String::new(),
            title: "Name".into(),
            subtitle: "sub".into(),
            kind,
            action,
            secondary_action: secondary,
            score: 0,
        }
    }

    #[test]
    fn sizes() {
        let _it = scoped(Lang::It);
        assert_eq!(format_size(532), "532 byte");
        assert_eq!(format_size(22_016), "21,5 KB");
        assert_eq!(format_size(1_288_490_189), "1,2 GB");
        assert_eq!(format_size(500 * 1024 * 1024), "500 MB");
    }

    #[test]
    fn times() {
        let _it = scoped(Lang::It);
        let t = LocalTime {
            year: 2026,
            month: 5,
            day: 7,
            hour: 9,
            minute: 3,
        };
        assert_eq!(t.to_string(), "07/05/2026 09:03");
    }

    #[test]
    fn file_preview() {
        let _it = scoped(Lang::It);
        let file = item(
            ItemKind::File,
            Action::OpenPath(PathBuf::from("/docs/report.pdf")),
            None,
        );
        assert_eq!(file.preview_source().as_deref(), Some("/docs/report.pdf"));
        let bare = build(&file, None);
        assert_eq!(bare.subtitle, "File");
        assert_eq!(bare.rows, [("Percorso", "/docs".to_owned())]);

        let details = FileDetails {
            type_name: Some("Documento PDF".into()),
            size: Some(2048),
            ..FileDetails::default()
        };
        let full = build(&file, Some(&details));
        assert_eq!(full.subtitle, "Documento PDF");
        assert_eq!(full.rows[0], ("Dimensione", "2 KB".to_owned()));
    }

    #[test]
    fn app_preview() {
        let _it = scoped(Lang::It);
        let packaged = item(
            ItemKind::Application,
            Action::LaunchApp {
                launch_id: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
            },
            None,
        );
        assert_eq!(packaged.preview_path(), None);
        assert!(
            packaged
                .preview_source()
                .unwrap()
                .starts_with("shell:AppsFolder")
        );
        assert_eq!(build(&packaged, None).subtitle, "App di Microsoft Store");

        let win32 = item(
            ItemKind::Application,
            Action::LaunchApp {
                launch_id: "code".into(),
            },
            Some(Action::RevealPath(PathBuf::from("/apps/Code.lnk"))),
        );
        assert_eq!(win32.preview_path(), Some(Path::new("/apps/Code.lnk")));
        let details = FileDetails {
            version: Some("1.2.3.4".into()),
            target: Some(PathBuf::from("/bin/code.exe")),
            ..FileDetails::default()
        };
        let preview = build(&win32, Some(&details));
        assert_eq!(preview.subtitle, "Applicazione");
        let labels: Vec<_> = preview.rows.iter().map(|r| r.0).collect();
        assert_eq!(labels, ["Versione", "Percorso", "Destinazione"]);
    }

    #[test]
    fn command_preview() {
        let _it = scoped(Lang::It);
        let command = item(
            ItemKind::Command,
            Action::System(crate::SystemCommand::Lock),
            None,
        );
        assert_eq!(command.preview_source(), None);
        let preview = build(&command, None);
        assert_eq!(preview.subtitle, "Comando di sistema");
        assert_eq!(preview.rows, [("Dettagli", "sub".to_owned())]);
    }
}
