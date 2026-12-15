//! The result model shared by the engine, the platform layer and the UI.

use std::path::PathBuf;

use crate::i18n;

/// The category of a result. The declaration order is the order in which
/// sections are shown in the launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemKind {
    Calculator,
    Weather,
    /// A flight's status.
    Flight,
    /// A stock quote.
    Stock,
    /// A place on a map (see [`crate::maps`]).
    Place,
    /// A GIF search on GIPHY (see [`crate::gifs`]).
    Gif,
    /// An emoji search (see [`crate::emoji`]).
    Emoji,
    Clock,
    /// A timer, the stopwatch or an alarm (see [`crate::timers`]).
    Timer,
    /// A Wikipedia article.
    Knowledge,
    /// A word's definitions (Wiktionary).
    Definition,
    /// A translated text (see [`crate::translate`]).
    Translation,
    Application,
    /// An installed game (see [`crate::games`]).
    Game,
    Command,
    /// A page or setting of the Windows Settings app.
    Setting,
    /// A quicklink (see [`crate::quicklinks`]).
    Quicklink,
    Snippet,
    /// A note (see [`crate::notes`]).
    Note,
    /// An entry of the clipboard history (see [`crate::clipboard`]).
    Clipboard,
    Folder,
    File,
    /// A file found by its contents.
    Content,
    Web,
}

impl ItemKind {
    /// Section title shown in the UI, in the active language.
    pub fn section_title(self) -> &'static str {
        let m = i18n::t();
        match self {
            Self::Calculator => m.section_calculator,
            Self::Weather => m.section_weather,
            Self::Flight => crate::flight::text().section,
            Self::Stock => crate::stocks::text().section,
            Self::Place => crate::maps::text().section,
            Self::Gif => crate::gifs::SECTION,
            Self::Emoji => crate::emoji::SECTION,
            Self::Clock => crate::world_clock::text().section,
            Self::Timer => crate::timers::text().section,
            Self::Knowledge => crate::wiki::text().section,
            Self::Definition => crate::dictionary::text().heading,
            Self::Translation => crate::translate::text().section,
            Self::Application => m.section_applications,
            Self::Game => crate::games::text().section,
            Self::Command => m.section_commands,
            Self::Setting => m.system_settings.section,
            Self::Quicklink => crate::quicklinks::text().section,
            Self::Snippet => m.snippets.section,
            Self::Note => crate::notes::text().section,
            Self::Clipboard => crate::clipboard::text().tag,
            Self::Folder => m.section_folders,
            Self::File => m.section_files,
            Self::Content => m.section_contents,
            Self::Web => m.section_web,
        }
    }
}

/// Built-in system commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemCommand {
    Lock,
    Sleep,
    Shutdown,
    Restart,
    SignOut,
    EmptyRecycleBin,
    OpenSettings,
    TaskManager,
    QuitLumen,
    /// Opens the settings view of the launcher.
    LumenSettings,
    /// Forgets where the launcher window was dragged to.
    ResetWindowPosition,
    /// Picks the colour of a pixel anywhere on the screen.
    PickColor,
}

impl SystemCommand {
    /// Every command, in the order they are listed.
    pub const ALL: [Self; 12] = [
        Self::Lock,
        Self::Sleep,
        Self::Shutdown,
        Self::Restart,
        Self::SignOut,
        Self::EmptyRecycleBin,
        Self::OpenSettings,
        Self::TaskManager,
        Self::QuitLumen,
        Self::LumenSettings,
        Self::ResetWindowPosition,
        Self::PickColor,
    ];

    /// Position in [`Self::ALL`] and in [`i18n::Messages::commands`].
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Name shown in the UI, in the active language.
    pub fn title(self) -> &'static str {
        self.text(i18n::t()).title
    }

    /// Name and search keywords in the language of `messages`.
    pub fn text(self, messages: &'static i18n::Messages) -> &'static i18n::CommandText {
        &messages.commands[self.index()]
    }

    /// `Lumen`'s own entries: found even with the "commands" result
    /// category switched off, so the settings can always be reached (and
    /// the colour picker, a tool of `Lumen`'s rather than of Windows).
    pub const fn is_lumen_own(self) -> bool {
        matches!(
            self,
            Self::QuitLumen | Self::LumenSettings | Self::ResetWindowPosition | Self::PickColor
        )
    }

    /// Commands that lose the user's work ask for a second <kbd>Enter</kbd>.
    pub const fn requires_confirmation(self) -> bool {
        matches!(self, Self::Shutdown | Self::Restart | Self::SignOut)
    }

    /// Stable identifier used for usage statistics.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Lock => "lock",
            Self::Sleep => "sleep",
            Self::Shutdown => "shutdown",
            Self::Restart => "restart",
            Self::SignOut => "sign-out",
            Self::EmptyRecycleBin => "empty-recycle-bin",
            Self::OpenSettings => "settings",
            Self::TaskManager => "task-manager",
            Self::QuitLumen => "quit",
            Self::LumenSettings => "lumen-settings",
            Self::ResetWindowPosition => "reset-window-position",
            Self::PickColor => "pick-color",
        }
    }
}

/// The entries of the snippet views (see [`crate::snippets`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnippetCommand {
    /// Opens the form that creates a snippet.
    Create,
    /// Opens the list of snippets, to edit or delete them.
    Manage,
}

impl SnippetCommand {
    /// Name shown in the UI, in the active language.
    pub fn title(self) -> &'static str {
        self.text(i18n::t()).title
    }

    /// Name and search keywords in the language of `messages`.
    pub fn text(self, messages: &'static i18n::Messages) -> &'static i18n::CommandText {
        match self {
            Self::Create => &messages.snippets.create,
            Self::Manage => &messages.snippets.manage,
        }
    }

    /// Stable identifier used for usage statistics.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Manage => "manage",
        }
    }
}

/// The entries of the notes window (see [`crate::notes`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoteCommand {
    /// Opens the notes window on a new, empty note.
    Create,
    /// Opens the notes window on the last note.
    Open,
}

impl NoteCommand {
    /// Name shown in the UI, in the active language.
    pub fn title(self) -> &'static str {
        self.text(crate::notes::text()).title
    }

    /// Name and search keywords in the language of `text`.
    pub fn text(self, text: &'static crate::notes::NotesText) -> &'static i18n::CommandText {
        match self {
            Self::Create => &text.create,
            Self::Open => &text.open,
        }
    }

    /// Stable identifier used for usage statistics.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Open => "open",
        }
    }
}

/// The entries of the clipboard history (see [`crate::clipboard`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipboardCommand {
    /// Shows the history in the launcher.
    Open,
    /// Switches the history on (the row shown while it is off).
    Enable,
    /// Deletes every entry.
    Clear,
}

impl ClipboardCommand {
    /// Stable identifier used for usage statistics.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Enable => "enable",
            Self::Clear => "clear",
        }
    }
}

/// The entries of the timers window (see [`crate::timers`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TimerCommand {
    /// Opens the window on a page.
    Open(crate::timers::Tab),
    /// Starts a timer (the window appears when it ends).
    StartTimer { duration_ms: i64, label: String },
    /// Sets an alarm (the window appears when it rings).
    SetAlarm { hour: u8, minute: u8, label: String },
}

/// What happens when a result is activated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Launch an application through its shell parsing name
    /// (an `AppUserModelID` for packaged apps, a known-folder path for Win32 apps).
    LaunchApp { launch_id: String },
    /// Start an installed game; `icon` is the shell parsing name of its
    /// icon (see [`crate::games::GameEntry::icon`]).
    LaunchGame {
        launch: crate::games::GameLaunch,
        icon: Option<String>,
    },
    /// Open a file or folder with its default handler.
    OpenPath(PathBuf),
    /// Show a file or folder selected in Explorer.
    RevealPath(PathBuf),
    /// Open an `http(s)` URL in the default browser.
    OpenUrl(String),
    /// Copy text to the clipboard (handled by the UI).
    CopyToClipboard(String),
    /// Open a page of the Windows Settings app (`ms-settings:clipboard`).
    OpenSetting(String),
    /// Run a built-in system command.
    System(SystemCommand),
    /// Open a snippet view (handled by the UI).
    Snippets(SnippetCommand),
    /// Open the notes window (handled by the UI).
    Notes(NoteCommand),
    /// Open a note, by id, in the notes window (handled by the UI).
    OpenNote(String),
    /// Open the timers window, start a timer or set an alarm (handled by
    /// the UI).
    Timers(TimerCommand),
    /// Show, switch on or clear the clipboard history (handled by the UI).
    Clipboard(ClipboardCommand),
    /// Put an entry of the clipboard history back on the clipboard and
    /// paste it into the window that was active (handled by the UI).
    PasteClip(u64),
    /// Put an entry of the clipboard history back on the clipboard.
    CopyClip(u64),
}

/// A single row in the result list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchItem {
    /// Stable key, unique across providers, used for frecency.
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: ItemKind,
    /// Run on <kbd>Enter</kbd>.
    pub action: Action,
    /// Run on <kbd>Ctrl</kbd>+<kbd>Enter</kbd>, if any.
    pub secondary_action: Option<Action>,
    /// Relevance; higher is better. Already includes the frecency boost
    /// once the engine has ranked the item.
    pub score: u32,
}

/// File types whose shell icon identifies the program rather than the
/// file type: executables, shortcuts and installers.
const OWN_ICON_EXTENSIONS: [&str; 8] =
    ["exe", "lnk", "url", "msi", "appref-ms", "ico", "cpl", "scr"];

impl SearchItem {
    /// Shell parsing name whose icon represents this item, for items that
    /// have an icon of their own: installed applications, and executables or
    /// shortcuts found on disk. Other items keep their generic glyph.
    pub fn icon_source(&self) -> Option<String> {
        match (&self.action, self.kind) {
            (Action::LaunchApp { launch_id }, _) => Some(format!(r"shell:AppsFolder\{launch_id}")),
            (Action::LaunchGame { icon, .. }, _) => icon
                .clone()
                .filter(|icon| !crate::util::is_remote_path(icon)),
            // An entry of the clipboard history: the program that copied it.
            (Action::PasteClip(_), ItemKind::Clipboard) => Some(self.subtitle.clone())
                .filter(|app| !app.is_empty() && !crate::util::is_remote_path(app)),
            (Action::OpenPath(path), ItemKind::File | ItemKind::Content) => {
                if crate::util::is_remote_path(&path.to_string_lossy()) {
                    return None;
                }
                let extension = path.extension()?.to_str()?.to_ascii_lowercase();
                OWN_ICON_EXTENSIONS
                    .contains(&extension.as_str())
                    .then(|| path.display().to_string())
            }
            _ => None,
        }
    }

    /// Short verb describing the primary action, shown next to the selection.
    pub fn action_hint(&self) -> &'static str {
        let m = i18n::t();
        match &self.action {
            Action::LaunchApp { .. }
            | Action::LaunchGame { .. }
            | Action::OpenPath(_)
            | Action::OpenSetting(_)
            | Action::System(SystemCommand::LumenSettings)
            | Action::Snippets(_)
            | Action::Notes(_)
            | Action::OpenNote(_)
            | Action::Timers(TimerCommand::Open(_))
            | Action::Clipboard(ClipboardCommand::Open) => m.action_open,
            Action::PasteClip(_) => crate::clipboard::text().paste,
            Action::RevealPath(_) => m.action_reveal,
            Action::OpenUrl(_) => m.action_open_in_browser,
            Action::CopyToClipboard(_) | Action::CopyClip(_) => m.action_copy,
            Action::System(_) | Action::Timers(_) | Action::Clipboard(_) => m.action_run,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: ItemKind, action: Action) -> SearchItem {
        SearchItem {
            id: String::new(),
            title: String::new(),
            subtitle: String::new(),
            kind,
            action,
            secondary_action: None,
            score: 0,
        }
    }

    #[test]
    fn apps_use_their_apps_folder_icon() {
        let app = item(
            ItemKind::Application,
            Action::LaunchApp {
                launch_id: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
            },
        );
        assert_eq!(
            app.icon_source().as_deref(),
            Some(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")
        );
    }

    #[test]
    fn games_use_their_icon() {
        let launch = crate::games::GameLaunch::open("steam://rungameid/1");
        let game = |icon: &str| {
            item(
                ItemKind::Game,
                Action::LaunchGame {
                    launch: launch.clone(),
                    icon: Some(icon.to_owned()),
                },
            )
        };
        assert_eq!(
            game(r"C:\Steam\steam\games\a.ico").icon_source().as_deref(),
            Some(r"C:\Steam\steam\games\a.ico")
        );
        assert_eq!(game(r"\\server\a.ico").icon_source(), None);
        assert_eq!(game("x").action_hint(), i18n::t().action_open);
    }

    #[test]
    fn executables_and_shortcuts_use_their_own_icon() {
        for name in [r"C:\Tools\App.EXE", r"C:\Desktop\Game.lnk", r"C:\Setup.msi"] {
            let file = item(ItemKind::File, Action::OpenPath(name.into()));
            assert_eq!(file.icon_source().as_deref(), Some(name), "{name}");
        }
    }

    #[test]
    fn documents_folders_and_commands_keep_the_glyph() {
        let document = item(ItemKind::File, Action::OpenPath(r"C:\notes.txt".into()));
        let no_extension = item(ItemKind::File, Action::OpenPath(r"C:\Makefile".into()));
        let folder = item(ItemKind::Folder, Action::OpenPath(r"C:\Tools.exe".into()));
        let command = item(ItemKind::Command, Action::System(SystemCommand::Lock));
        for other in [document, no_extension, folder, command] {
            assert_eq!(other.icon_source(), None, "{other:?}");
        }
    }
}
