//! File-type filters, the tags of the search bar.
//!
//! Like in Spotlight, typing a file type ("pdf", ".psd", "immagini") and
//! pressing <kbd>Tab</kbd> turns the word into a tag: the search then lists
//! only files of that type, with or without further text. A filter is either
//! one extension or a [`FileKind`], a family of extensions whose name and
//! keywords are translated (see [`crate::i18n::FilterText`]) and accepted in
//! the active language and in English.
//!
//! A folder can be a tag as well: `/documenti` lists only folders, and
//! <kbd>Tab</kbd> on one of them makes it the tag, so the search covers only
//! what is inside it (see [`Filters::folder`] and [`folder_query`]).

use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::file_date::DateRange;
use crate::i18n;

/// A family of file types with a translated name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKind {
    Images,
    Documents,
    Videos,
    Audio,
    Archives,
    Folders,
}

impl FileKind {
    /// Number of kinds.
    pub const COUNT: usize = 6;
    /// Every kind, in the order the filters are listed.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Images,
        Self::Documents,
        Self::Videos,
        Self::Audio,
        Self::Archives,
        Self::Folders,
    ];

    /// Lower-case extensions of the kind; empty for [`Self::Folders`].
    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Images => &[
                "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "webp", "heic", "heif", "avif",
                "svg", "ico", "psd", "raw", "cr2", "cr3", "nef", "arw", "dng", "orf", "jfif",
            ],
            Self::Documents => &[
                "pdf", "doc", "docx", "docm", "odt", "rtf", "txt", "md", "xls", "xlsx", "xlsm",
                "ods", "csv", "ppt", "pptx", "odp", "epub", "xps", "one", "tex",
            ],
            Self::Videos => &[
                "mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "mpg", "mpeg", "flv", "3gp",
                "mts", "m2ts", "vob",
            ],
            Self::Audio => &[
                "mp3", "wav", "flac", "aac", "ogg", "oga", "m4a", "wma", "opus", "aiff", "aif",
                "mid", "midi", "alac", "ape",
            ],
            Self::Archives => &[
                "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "cab", "iso", "img",
                "lz", "lzma",
            ],
            Self::Folders => &[],
        }
    }

    /// Name and keywords in the language of `messages`.
    pub fn text(self, messages: &'static i18n::Messages) -> &'static i18n::CommandText {
        &messages.filters.kinds[self as usize]
    }

    /// Translated name, e.g. "Immagini".
    pub fn label(self) -> &'static str {
        self.text(i18n::t()).title
    }
}

/// Other extensions a bare word is recognised as (a dot in front, as in
/// `.blend`, makes any extension a filter).
const OTHER_EXTENSIONS: [&str; 40] = [
    "exe", "msi", "lnk", "url", "bat", "cmd", "ps1", "py", "rs", "js", "ts", "tsx", "jsx", "json",
    "xml", "html", "htm", "css", "c", "cpp", "h", "hpp", "java", "cs", "go", "toml", "yaml", "yml",
    "ini", "log", "sql", "dll", "ttf", "otf", "woff", "apk", "torrent", "ics", "vcf", "eml",
];

/// The longest extension accepted after a dot.
const MAX_EXTENSION_LEN: usize = 12;

/// What a tag of the search bar keeps.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FileFilter {
    /// One lower-case extension, without the dot.
    Extension(String),
    Kind(FileKind),
}

impl FileFilter {
    /// Recognises one word as a filter: a kind name or keyword (active
    /// language or English), a known extension, or `.` + any extension.
    pub fn parse(word: &str) -> Option<Self> {
        let lower = word.trim().to_lowercase();
        if lower.is_empty() || lower.contains(char::is_whitespace) {
            return None;
        }
        if let Some(ext) = lower.strip_prefix('.') {
            let valid = !ext.is_empty()
                && ext.len() <= MAX_EXTENSION_LEN
                && ext.chars().all(|c| c.is_ascii_alphanumeric());
            return valid.then(|| Self::Extension(ext.to_owned()));
        }
        for messages in i18n::keyword_languages() {
            for kind in FileKind::ALL {
                let text = kind.text(messages);
                if text.title.to_lowercase() == lower || text.keywords.contains(&lower.as_str()) {
                    return Some(Self::Kind(kind));
                }
            }
        }
        let known = FileKind::ALL
            .iter()
            .flat_map(|k| k.extensions().iter())
            .chain(OTHER_EXTENSIONS.iter())
            .any(|e| *e == lower);
        known.then_some(Self::Extension(lower))
    }

    /// The tag's text: "PDF", or the kind's translated name.
    pub fn label(&self) -> String {
        match self {
            Self::Extension(ext) => ext.to_uppercase(),
            Self::Kind(kind) => kind.label().to_owned(),
        }
    }

    /// Whether a file or folder with this lower-case name passes.
    pub fn matches(&self, lower_name: &str, is_dir: bool) -> bool {
        match self {
            Self::Kind(FileKind::Folders) => is_dir,
            _ if is_dir => false,
            Self::Extension(ext) => extension_of(lower_name) == Some(ext.as_str()),
            Self::Kind(kind) => {
                extension_of(lower_name).is_some_and(|e| kind.extensions().contains(&e))
            }
        }
    }
}

/// The result category of a file or folder, switched on and off in the
/// settings (see [`crate::config::ResultsConfig`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileType {
    Folder,
    Pdf,
    /// Any other [`FileKind::Documents`] extension.
    Document,
    Image,
    Video,
    Music,
    Archive,
    Other,
}

impl FileType {
    /// The category of a file or folder with this lower-case name.
    pub fn of(lower_name: &str, is_dir: bool) -> Self {
        if is_dir {
            return Self::Folder;
        }
        let Some(ext) = extension_of(lower_name) else {
            return Self::Other;
        };
        if ext == "pdf" {
            return Self::Pdf;
        }
        [
            (FileKind::Documents, Self::Document),
            (FileKind::Images, Self::Image),
            (FileKind::Videos, Self::Video),
            (FileKind::Audio, Self::Music),
            (FileKind::Archives, Self::Archive),
        ]
        .into_iter()
        .find(|(kind, _)| kind.extensions().contains(&ext))
        .map_or(Self::Other, |(_, ty)| ty)
    }

    const fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// Places whose content the settings can hide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    /// `Windows`, `ProgramData`, `$Recycle.Bin` at the root of a drive,
    /// and every `AppData`.
    SystemFolders,
    /// `Program Files` and `Program Files (x86)` at the root of a drive.
    ProgramFiles,
    /// `node_modules`, `.git`, `target` and other tool folders, anywhere.
    DevFolders,
}

/// Tool folders hidden by [`Place::DevFolders`].
const DEV_DIRS: [&str; 15] = [
    "node_modules",
    ".git",
    ".svn",
    ".hg",
    "target",
    ".cache",
    ".venv",
    "__pycache__",
    ".vs",
    ".idea",
    ".gradle",
    ".cargo",
    ".rustup",
    ".npm",
    ".nuget",
];

impl Place {
    /// The place a directory with this lower-case name starts;
    /// `at_root` when it is directly in the root of a drive.
    pub fn of_dir(lower_name: &str, at_root: bool) -> Option<Self> {
        match lower_name {
            "appdata" => Some(Self::SystemFolders),
            "windows" | "programdata" | "$recycle.bin" if at_root => Some(Self::SystemFolders),
            "program files" | "program files (x86)" if at_root => Some(Self::ProgramFiles),
            name if DEV_DIRS.contains(&name) => Some(Self::DevFolders),
            _ => None,
        }
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The result categories and places switched off in the settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Hidden {
    types: u16,
    places: u8,
}

impl Hidden {
    /// What `config` hides.
    pub fn from_config(config: &Config) -> Self {
        let r = &config.results;
        let f = &config.file_search;
        let mut hidden = Self::default();
        for (shown, ty) in [
            (r.folders, FileType::Folder),
            (r.pdf, FileType::Pdf),
            (r.documents, FileType::Document),
            (r.images, FileType::Image),
            (r.videos, FileType::Video),
            (r.music, FileType::Music),
            (r.archives, FileType::Archive),
            (r.other_files, FileType::Other),
        ] {
            if !shown {
                hidden.types |= ty.bit();
            }
        }
        for (excluded, place) in [
            (f.exclude_system_folders, Place::SystemFolders),
            (f.exclude_program_files, Place::ProgramFiles),
            (f.exclude_dev_folders, Place::DevFolders),
        ] {
            if excluded {
                hidden.places |= place.bit();
            }
        }
        hidden
    }

    /// Nothing is hidden.
    pub const fn is_empty(self) -> bool {
        self.types == 0 && self.places == 0
    }

    /// Files of type `ty` are hidden.
    pub const fn hides_type(self, ty: FileType) -> bool {
        self.types & ty.bit() != 0
    }

    /// What is inside `place` is hidden.
    pub const fn hides_place(self, place: Place) -> bool {
        self.places & place.bit() != 0
    }

    /// Whether `path` is, or is inside, a hidden place. Reads the path
    /// alone: `C:\Program Files\App` is in `Program Files`, `C:\Users\
    /// mario\AppData\x` in the system folders.
    pub fn hides_location(self, path: &Path) -> bool {
        if self.places == 0 {
            return false;
        }
        let lower = path.to_string_lossy().to_lowercase();
        // Skip the drive (`c:`) or an empty part before a leading `\`.
        lower
            .split(['\\', '/'])
            .filter(|part| !part.is_empty())
            .skip(1)
            .enumerate()
            .filter_map(|(i, part)| Place::of_dir(part, i == 0))
            .any(|place| self.hides_place(place))
    }
}

/// What a search is limited to: a file type, a folder, both or nothing;
/// and what the settings hide.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Filters {
    pub kind: Option<FileFilter>,
    /// Only what is inside this folder (at any depth).
    pub folder: Option<PathBuf>,
    /// Result categories and places switched off in the settings. A tag
    /// overrides them: with a type tag (`pdf`) the hidden types are
    /// shown, inside a tagged folder the hidden places are.
    pub hidden: Hidden,
    /// Only files modified in this range ("file di ieri"); folders only
    /// with the folders tag.
    pub modified: Option<DateRange>,
}

impl Filters {
    /// No tag (whatever [`Self::hidden`] holds).
    pub fn is_empty(&self) -> bool {
        self.kind.is_none() && self.folder.is_none() && self.modified.is_none()
    }

    /// Only folders, inside `folder` when given: the `/` search.
    pub fn folders_in(folder: Option<PathBuf>) -> Self {
        Self {
            kind: Some(FileFilter::Kind(FileKind::Folders)),
            folder,
            hidden: Hidden::default(),
            modified: None,
        }
    }

    /// The result types hidden in this search: none under a type tag.
    pub fn hidden_types(&self) -> bool {
        self.kind.is_none() && self.hidden.types != 0
    }

    /// The places hidden in this search: none inside a tagged folder.
    pub fn hidden_places(&self) -> bool {
        self.folder.is_none() && self.hidden.places != 0
    }

    /// Whether a result at `path` is kept by the settings (see
    /// [`Self::hidden`]).
    pub fn keeps(&self, path: &Path, is_dir: bool) -> bool {
        if self.hidden_types() {
            let lower = path
                .file_name()
                .map_or_default(|n| n.to_string_lossy().to_lowercase());
            if self.hidden.hides_type(FileType::of(&lower, is_dir)) {
                return false;
            }
        }
        !(self.hidden_places() && self.hidden.hides_location(path))
    }
}

/// The character that, typed first, searches folders only (`/documenti`).
pub const FOLDER_PREFIX: char = '/';

/// The folder name searched for by a query starting with [`FOLDER_PREFIX`]:
/// `"/documenti"` → `"documenti"`; `None` for any other query.
pub fn folder_query(query: &str) -> Option<&str> {
    query
        .trim_start()
        .strip_prefix(FOLDER_PREFIX)
        .map(str::trim_start)
}

/// The name a folder tag shows: the folder's last component, or the
/// drive (`C:`) for a root.
pub fn folder_label(folder: &Path) -> String {
    folder.file_name().map_or_else(
        || {
            folder
                .display()
                .to_string()
                .trim_end_matches('\\')
                .to_owned()
        },
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Text after the last dot of a name, unless the dot starts the name.
fn extension_of(lower_name: &str) -> Option<&str> {
    match lower_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => Some(ext),
        _ => None,
    }
}

/// Splits the filter off the end of a query: `"fattura pdf"` → `("fattura",
/// PDF)`. `None` when the last word is not a filter.
pub fn split_last_word(query: &str) -> Option<(String, FileFilter)> {
    let trimmed = query.trim_end();
    let (rest, word) = match trimmed.rsplit_once(char::is_whitespace) {
        Some((rest, word)) => (rest.trim_end(), word),
        None => ("", trimmed),
    };
    let filter = FileFilter::parse(word)?;
    Some((rest.to_owned(), filter))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    #[test]
    fn extensions() {
        assert_eq!(
            FileFilter::parse("PDF"),
            Some(FileFilter::Extension("pdf".into()))
        );
        assert_eq!(
            FileFilter::parse(".blend"),
            Some(FileFilter::Extension("blend".into()))
        );
        assert_eq!(FileFilter::parse("fattura"), None);
        assert_eq!(FileFilter::parse("."), None);
        assert_eq!(FileFilter::parse(".a b"), None);
    }

    #[test]
    fn kinds_in_the_active_language_and_english() {
        let _it = scoped(Lang::It);
        assert_eq!(
            FileFilter::parse("Immagini"),
            Some(FileFilter::Kind(FileKind::Images))
        );
        assert_eq!(
            FileFilter::parse("images"),
            Some(FileFilter::Kind(FileKind::Images))
        );
        assert_eq!(
            FileFilter::parse("cartelle"),
            Some(FileFilter::Kind(FileKind::Folders))
        );
        assert_eq!(FileFilter::Kind(FileKind::Videos).label(), "Video");
        let _de = scoped(Lang::De);
        assert_eq!(
            FileFilter::parse("bilder"),
            Some(FileFilter::Kind(FileKind::Images))
        );
    }

    #[test]
    fn matching() {
        let pdf = FileFilter::Extension("pdf".into());
        assert!(pdf.matches("tesi.pdf", false));
        assert!(!pdf.matches("tesi.pdf", true));
        assert!(!pdf.matches("pdf", false));
        assert!(!pdf.matches(".pdf", false));
        let images = FileFilter::Kind(FileKind::Images);
        assert!(images.matches("foto.jpeg", false));
        assert!(!images.matches("foto.txt", false));
        assert!(FileFilter::Kind(FileKind::Folders).matches("documenti", true));
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "splits Windows paths")]
    fn folder_queries() {
        assert_eq!(folder_query("/documenti"), Some("documenti"));
        assert_eq!(folder_query("  / foto "), Some("foto "));
        assert_eq!(folder_query("/"), Some(""));
        assert_eq!(folder_query("documenti/"), None);
        assert_eq!(
            folder_label(Path::new(r"C:\Users\mario\Documents")),
            "Documents"
        );
        assert_eq!(folder_label(Path::new("C:\\")), "C:");
    }

    #[test]
    fn file_types() {
        assert_eq!(
            FileType::of("tesi.PDF".to_lowercase().as_str(), false),
            FileType::Pdf
        );
        assert_eq!(FileType::of("tesi.docx", false), FileType::Document);
        assert_eq!(FileType::of("foto.jpg", false), FileType::Image);
        assert_eq!(FileType::of("song.flac", false), FileType::Music);
        assert_eq!(FileType::of("app.exe", false), FileType::Other);
        assert_eq!(FileType::of("makefile", false), FileType::Other);
        assert_eq!(FileType::of("foto.jpg", true), FileType::Folder);
    }

    fn hiding(edit: impl FnOnce(&mut Config)) -> Filters {
        let mut config = Config::default();
        edit(&mut config);
        Filters {
            hidden: Hidden::from_config(&config),
            ..Filters::default()
        }
    }

    #[test]
    fn hidden_places() {
        let filters = hiding(|c| {
            c.file_search.exclude_program_files = true;
            c.file_search.exclude_system_folders = true;
        });
        let kept = |p: &str| filters.keeps(Path::new(p), false);
        assert!(!kept(r"C:\Program Files\Steam\steam.exe"));
        assert!(!kept(r"D:\Program Files (x86)\x.txt"));
        assert!(!kept(r"C:\Users\mario\AppData\Local\x.log"));
        assert!(!kept(r"C:\Windows\notepad.exe"));
        assert!(!kept(r"C:\ProgramData\x.ini"));
        // Only at the root of a drive.
        assert!(kept(r"C:\Users\mario\Documents\Program Files\note.txt"));
        assert!(kept(r"C:\Users\mario\Documents\Windows\note.txt"));
        assert!(kept(r"C:\Users\mario\Documents\tesi.pdf"));
        // Development folders stay.
        assert!(kept(r"C:\src\app\node_modules\x.js"));
        // Inside a tagged folder the place is searched.
        let inside = Filters {
            folder: Some(PathBuf::from(r"C:\Program Files")),
            ..filters.clone()
        };
        assert!(inside.keeps(Path::new(r"C:\Program Files\Steam\steam.exe"), false));
    }

    #[test]
    fn hidden_types() {
        let filters = hiding(|c| {
            c.results.pdf = false;
            c.results.folders = false;
        });
        assert!(!filters.keeps(Path::new(r"C:\a\tesi.pdf"), false));
        assert!(!filters.keeps(Path::new(r"C:\a\Progetti"), true));
        assert!(filters.keeps(Path::new(r"C:\a\tesi.docx"), false));
        // A `pdf` tag shows them anyway.
        let tagged = Filters {
            kind: Some(FileFilter::Extension("pdf".into())),
            ..filters
        };
        assert!(tagged.keeps(Path::new(r"C:\a\tesi.pdf"), false));
        assert!(Filters::default().keeps(Path::new(r"C:\a\tesi.pdf"), false));
    }

    #[test]
    fn last_word() {
        assert_eq!(
            split_last_word("fattura enel pdf "),
            Some(("fattura enel".into(), FileFilter::Extension("pdf".into())))
        );
        assert_eq!(
            split_last_word("txt"),
            Some((String::new(), FileFilter::Extension("txt".into())))
        );
        assert_eq!(split_last_word("pdf fattura"), None);
    }
}
