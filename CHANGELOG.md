# Changelog

All notable changes to Lumen are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.3] - 2026-12-15

### Fixed

- Fixed miss matching in hours timeline for other days

## [0.5.2]

### Added
-- **Weather by day** as OS X El Capitan Spotlight now you can lookup weather by day.

## [0.5.1]

### Added

- **GIF search**, like Raycast: `gifs` + <kbd>Tab</kbd> (or `gifs cats`, then <kbd>Enter</kbd>)
  shows GIPHY's GIFs in one grid across the window, its trending ones while nothing is typed.
  The arrows move in the grid; <kbd>Enter</kbd> pastes the selected GIF where you were (as a
  file, so chat apps keep it animated), <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it. Only the
  GIF under the mouse, or else the selected one, is animated, to keep memory low. Needs a
  free GIPHY key (Settings › GIF, stored encrypted); `gif` alone still filters `.gif` files.
- **Emoji search**, like the Windows emoji panel (<kbd>Win</kbd>+<kbd>.</kbd>) in the GIF grid:
  `emoji` or `emojis` + <kbd>Tab</kbd> (or `emoji heart`, then <kbd>Enter</kbd>) shows the
  emoji found, by name and keyword in the interface language and in English (`cuore`,
  `pollice`, `citta` finds "città"); with nothing typed, the most used ones and then every
  emoji by group. <kbd>Enter</kbd> pastes the selected emoji where you were,
  <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it; the footer shows its name. Skin tone in
  Settings › Emoji. Works offline: Unicode's emoji (17.0) and CLDR's names in the 24
  languages are embedded (about 800 KB), only the current language is read when the grid
  opens, and emoji that the installed Segoe UI Emoji cannot draw are left out.
- **Notes and snippets listed in the launcher**, like Raycast: "Open notes" now lists the notes
  inside the launcher (Today, Yesterday, Earlier, the most recently changed first) with a
  search bar that finds them by title or text, instead of opening the notes window on the
  last one. The selected note is drawn on the window's own background with its Markdown
  formatting (headings, bold, lists, tasks, quotes, code), then an "Information" section like
  the clipboard history's: title, characters, words, created, modified. <kbd>Enter</kbd> opens
  it in the notes window, <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies its text,
  <kbd>Ctrl</kbd>+<kbd>N</kbd> writes a new one, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd>
  moves it to "recently deleted". "Manage snippets" is the same list for the snippets (by
  name, searched by name or code): the code on the background, then name, lines, characters
  and words; <kbd>Enter</kbd> copies, <kbd>Ctrl</kbd>+<kbd>E</kbd> edits,
  <kbd>Ctrl</kbd>+<kbd>N</kbd> creates, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd> deletes
  (pressed twice). A note or snippet found by the ordinary search shows the same panel.
- **Notes from selected text**: select text in any program (a page in Chrome, a document, an
  email) and press <kbd>Alt</kbd>+<kbd>N</kbd>: the new note starts with that text and its
  window opens beside the mouse pointer, on that pointer's monitor and inside its work area.
  The text is read through UI Automation, which leaves the clipboard alone; where a program
  does not offer it, Lumen copies the selection and then puts the clipboard back as it was
  (that copy is not added to Lumen's clipboard history). Nothing is read from programs running
  as administrator, and no copy is typed into terminals, code editors, remote desktops or
  virtual machines. Can be turned off in Settings › Notes (`notes.selected_text`).
- **Days to a date**, answered inline like a calculation: `days until 16 dec` = 1 day,
  `giorni al 25 dicembre`, `quanti giorni mancano a natale`, `days since 1 jan`. Dates can be
  written with the month name or abbreviation (`16 dic`, `dec 16th`, `1° gennaio 2028`),
  as numbers (`16/12`, `16.12.2027`, `2027-12-16`) or as a named day (`christmas`,
  `capodanno`, `ferragosto`). A date without a year is the next one for "until" and the last
  one for "since"; with a year, a date on the other side of today is shown as "14 days ago"
  or "in 5 days". The side panel shows the full date with its weekday; <kbd>Enter</kbd> copies
  the answer, <kbd>Ctrl</kbd>+<kbd>Enter</kbd> the number alone. Phrases in English, Italian,
  German, French, Spanish and Portuguese, listed in Settings › Keywords.

### Changed

- <kbd>Alt</kbd>+<kbd>N</kbd> now always starts a new note instead of reopening the last one
  (an empty note already open is reused). It still hides the notes window when that is in
  front; the launcher's "Open notes" and <kbd>Ctrl</kbd>+<kbd>P</kbd> reach the older notes.

- Lumen uses less memory: the file index takes about 12% less (30.6 MB instead of 34.7 MB for
  526,000 files), and the icon and preview caches are limited by size, dropping the pictures
  shown longest ago.

### Fixed

- **Settings follow the arrows**: moving with <kbd>↑</kbd>/<kbd>↓</kbd> past the visible
  categories or options now scrolls the list to keep the selected one in view, in both
  directions (wrapping to the top or bottom too); the category list was not scrollable by
  keyboard at all. The list also returns to the selected quicklink after its form closes.
- The index service frees a client's slot as soon as it notices that Lumen has closed. With a
  drive where nothing changes the slot stayed taken, and after a few restarts Lumen waited 15
  seconds and asked for administrator rights.

## [0.5.0] - 2026-12-14

### Added

- **Colour preview**, as in Raycast: typing a colour as `#hex` (3, 4, 6 or 8 digits),
  `rgb()`/`rgba()` or `hsl()`/`hsla()` shows it as the first calculator result, with a
  swatch in the row and a side panel with a large swatch and its HEX, RGB, HSL, HSB and
  OKLCH notations; clicking a row copies it. <kbd>Enter</kbd> copies the HEX,
  <kbd>Ctrl</kbd>+<kbd>Enter</kbd> the RGB. A hex typed with `#` also shows its `rgb(…)`
  inline in the search bar.
- **Pick Color**: the `Pick Color` command (`scegli colore`, `contagocce`, `pick color`,
  `eyedropper`… in the interface language) hides the launcher and freezes the screen; a
  round magnifying loupe under the cursor, like the one of macOS, shows the pixels around
  it and the colour's hex. A click or <kbd>Enter</kbd> picks the pixel, the arrow keys move
  by one pixel (ten with <kbd>Shift</kbd>), <kbd>Esc</kbd> or a right click cancels. The
  picked colour is copied as HEX and opened in the launcher's colour panel. Works across
  monitors with different scaling.
- **Clipboard history: images and files.** Pictures (PNG, bitmaps, screenshots) and files
  copied in Explorer are recorded too, besides text; pictures are kept as encrypted files
  next to the history (up to 24 MB each).
- **Clipboard history: pinned entries.** <kbd>Ctrl</kbd>+<kbd>.</kbd> pins an entry: pinned
  entries are listed first and never expire.
- **Clipboard history: type filter.** <kbd>Ctrl</kbd>+<kbd>P</kbd> switches the list between
  all entries, text, links, images and files.
- **Clipboard history: Raycast-like panel.** The selected entry is shown in full on the
  right (text, picture preview or file list), with an *Information* block anchored at the
  bottom: source app, content type, characters and words, dimensions and size of a
  picture, path and size of a single file, and when it was copied. A copied colour shows
  its swatch in the list and in the panel.
- **Games**: the games installed with the EA app (or Origin) are listed too, with their
  name in the interface language and their icon; <kbd>Enter</kbd> starts them through the
  EA app (`origin2://game/launch`). The EA app's own list is encrypted, so Lumen finds
  their folders in the registry (`EA Games` keys, the EA installer's uninstall entries)
  and in `Program Files\EA Games`, and reads `__Installer\installerdata.xml` in each.

### Security

- **API keys are stored encrypted.** The Azure Translator, Finnhub and AeroDataBox keys
  are written to `config.toml` as `"dpapi:…"`, encrypted with DPAPI for your Windows
  account, so other accounts and copies of the file on another PC cannot read them. Keys
  already in the file in clear, or typed there by hand, are encrypted the next time Lumen
  starts; comments and the rest of the file are kept. A key that cannot be decrypted
  (copied from another account or PC) is ignored, with a warning in the log, until it is
  typed again. Keys never appear in logs or debug output.

### Changed

- **Wikipedia panel**: the Wikidata facts now sit at the bottom of the panel, just above
  the link to the article, like the *Information* block of the clipboard history.

## [0.4.0] - 2026-12-14

### Added

- **Games**: a new *Games* section, like Raycast's, lists the games installed with Steam
  (every library folder, localized names), Epic Games, GOG, Ubisoft Connect, Battle.net,
  Riot (League of Legends, Teamfight Tactics), Rockstar Games and the Xbox app, with their
  icon; <kbd>Enter</kbd> starts the game through its launcher, <kbd>Ctrl</kbd>+<kbd>Enter</kbd>
  opens its folder. Typing `games` (or `giochi`, `spiele`… in the interface language)
  lists them all. Their Start-menu shortcuts no longer appear among the applications. The
  list is read in the background and checked again (at most once a minute) when the
  launcher opens, so a game just installed shows up. Switch it off in
  *Settings → Results* (`results.games`). EA app games are not listed yet.
- **Clipboard history**, as in Spotlight: <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> or the
  keyword `appunti` (`clipboard` in English) lists the text copied recently, grouped by day,
  with a panel showing the text, the app it came from and when it was copied.
  <kbd>Enter</kbd> pastes it into the window that was in front, <kbd>Ctrl</kbd>+<kbd>Enter</kbd>
  copies it, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd> deletes it. Off by default: switch
  it on in *Settings → Clipboard* (`[clipboard]`), where you choose how long entries are
  kept (30 minutes to 30 days), the hotkey and the apps to ignore (password managers such
  as KeePass, Bitwarden and 1Password by default). Content that apps mark as private is
  never recorded, and the history is stored encrypted for your Windows account (DPAPI).
- **Quicklinks**, as in Raycast: 15 built-in sites (`google`, `youtube`, `wikipedia`, `maps`,
  `translate`, `amazon`, `github`, `chatgpt`, `claude`…) followed by a search
  (`google gatti`) open the search directly; <kbd>Tab</kbd> on a keyword turns it into a tag
  (*Google*) so that everything typed next is searched there. Add your own links with a
  `{query}` placeholder, or switch built-in ones off, in *Settings → Quicklinks*
  (`[quicklinks]`).
- **Text translation**: `traduci in inglese` (or `translate to German`, in any interface
  language) followed by <kbd>Tab</kbd> turns into a tag (*Rileva lingua → Inglese*); the
  text typed next is translated in a side panel and <kbd>Enter</kbd> copies the translation.
  Works out of the box with MyMemory, or with Azure AI Translator (2 million characters a
  month free) once a key and region are set in *Settings → Traduzione* (`[translate]`).
- **Notes formatting toolbar**, like Raycast Notes: a row of buttons at the bottom of an open
  note (headings, bold, italic, strikethrough, code, link, lists, tasks, quote, code block)
  showing the block the cursor is in, with tooltips naming each shortcut, and the word count
  on the right.
- `lumen.exe` carries version information (shown in *Properties → Details*), taken from the
  workspace version.

### Fixed

- Settings: a text field (an API key, say) is saved when you click another row, as with
  <kbd>Enter</kbd>, instead of being discarded.

### Security

- Game discovery ignores network (UNC), device and mapped network paths found in launcher
  manifests, so a crafted manifest cannot make Lumen contact a remote server; the manifests
  and the game executables are used only when owned by `SYSTEM`, the administrators,
  `TrustedInstaller` or the current user, and paths with alternate data streams are
  rejected.
- The Riot client is located from the registry before the `RiotClientInstalls.json` file in
  `%ProgramData%`, which any user can write.
- With an Azure key set, a failed translation reports the error (an invalid key, say)
  instead of silently sending the text to MyMemory.
- Request URLs (which can hold the text being translated) are no longer written to errors
  and logs, nor is the text of a failed action.
- URLs opened from the launcher and quicklinks are checked more strictly: quotes,
  whitespace and control characters, `@` and backslashes in the host are rejected.
- The clipboard history checks again, after opening the clipboard, that the content is not
  marked as excluded from history.

## [0.3.2] - 2026-12-14

### Added

- **Light mode**: a new *Appearance* option in *Settings → General* (`appearance` in
  `config.toml`): `System` (the default) follows the Windows app mode, or `Light` / `Dark`.
  It applies live to the launcher, notes and timers windows, the flight map and the stock
  chart.

### Changed

- New Raycast-like look: the launcher is a veil over the blurred desktop (about 65 % dark in
  the dark theme) and the selected row is a neutral translucent highlight instead of the
  accent colour.

### Security

- The `%ProgramData%\Lumen\logs` folder of the index service is made admin-only before it is
  written to, so a folder created beforehand by an ordinary user cannot redirect the log
  rotation (done as `SYSTEM`) to another file.
- Elevated processes (setup, uninstall, index helper) now log to
  `%ProgramData%\Lumen\logs` instead of `%LOCALAPPDATA%`, which any program of the user
  can change.
- The uninstaller no longer copies itself to `%TEMP%` to run elevated: it runs from the
  installation folder and renames its own executable aside, deleted at the next restart.
- `lumen.exe` loads its DLLs from `System32` only, so a DLL placed next to it (in
  `Downloads`, say) never runs as administrator.
- The installation folder comes from the shell's known folder, not from the `ProgramFiles`
  environment variable, which a user can redefine; it is made admin-only before the
  service is pointed at it.
- The index service's pipe is readable only by the user the installation was made for, and
  the elevated helper and launcher open pipes without allowing the server to impersonate
  them.

## [0.3.1] - 2026-12-14

### Changed

- Weather data is now always downloaded gzip-compressed.

## [0.3.0] - 2026-12-14

### Added

- **Stocks**, as in Spotlight: a symbol in capitals (`AAPL`, `BRK.B`, `ENI.MI`) or a company
  after a keyword in any supported language (`azioni apple`, `aapl stock`, `Aktie SAP`) shows
  the price and change, and a panel with the day's chart against the previous close, the
  volume, the day's and 52-week range, the average volume and, with a free Finnhub key
  (`[stocks] finnhub_key`), the P/E. Well-known symbols typed in lower case (`aapl`) are
  listed below the other results and looked up only when selected. Data from Yahoo Finance
  (personal use).
- **Files by date**, as in Spotlight: `file di ieri`, `pdf della settimana scorsa`,
  `fattura modificata il mese scorso`, `files from last week` list only files modified in
  that period (today, yesterday, this/last week, month or year), in the interface language
  and in English. Tab turns the date into a tag. The index now keeps each file's
  modification time, read from the master file table and kept current by the USN journal
  (about 4 bytes per file); the index service is updated automatically (one UAC prompt).

## [0.2.0] - 2026-12-14

### Added

- **Timers, stopwatch and alarms** in a floating window, like the notes window. Start them
  from the launcher in any supported language (`timer 5 min pasta`, `1h30 timer`, `25:00`,
  `alarm 7pm gym`, `sveglia alle 7:30`). They keep running while the window is closed: when a
  timer ends or an alarm is due, the window appears on top and a Windows alarm sound plays
  until it is stopped or snoozed. Timers and alarms survive a restart and are saved in
  `%APPDATA%\Lumen\timers.json`.
- New `[timers]` settings: `hotkey` (none by default), `always_on_top` and `sound` (the
  Windows alarm sound or one of `Alarm01`–`Alarm10`, `Ring01`–`Ring10`, previewed when
  changed in the settings view).
- **Keyword reference** in the settings view: a new category lists every keyword of the
  launcher, grouped by feature, in any of the supported languages. It is read from the same
  tables the parsers use, so it always matches what Lumen understands.
- Angle conversions in every supported language: radians are recognised by their name in all
  24 languages, and the word for "degrees" means an angle when the other unit is an angle
  (`90 gradi in radianti`, `1 rad in Grad`).
- GitHub Actions workflow that builds `lumen.exe` and publishes a GitHub release when a
  version tag is pushed.

### Changed

- A percentage `N%` is now always read as `N/100`, so `20% * 100` answers `20` instead of
  `2000%`, and `20% of 80` works with the word for "of" in every supported language
  (`20% di 80`, `20 % von 80`). A `%` followed by a number is still the remainder operator
  (`10 % 3`).

## [0.1.0] - 2026-12-13

First public release.

### Added

- Launcher window opened with <kbd>Alt</kbd>+<kbd>Space</kbd> (configurable), rendered on
  the GPU with GPUI, with word-aware matching (prefix, substring, acronyms) and frecency
  ranking.
- **Applications**: Win32 and Store/MSIX apps from the shell's `AppsFolder`, with icons.
- **Files and folders** on every fixed NTFS drive, read from the master file table and kept
  up to date with the USN change journal, with Images, Videos and Music sections.
- **Lumen Index** Windows service (`LocalSystem`) that reads the volumes and streams events
  to the non-elevated launcher over a verified named pipe; falls back to an elevated helper,
  then to a parallel folder walk.
- **Type and folder filters** turned into tags with <kbd>Tab</kbd> (`pdf`, `/documents`), and
  an option to hide development folders (`node_modules`, `.git`, `target`, ...).
- **File contents** search through the Windows Search index.
- **Windows Settings** search: about 1,000 pages and options from the Settings app's own
  index.
- **System commands**: lock, sleep, shut down, restart, sign out, empty Recycle Bin, with a
  confirmation for the destructive ones.
- **URLs and paths** opened directly.
- **Calculator** powered by fend, with a time budget.
- **Unit conversion**, Spotlight-style, with a panel of related units.
- **Currency conversion** with European Central Bank rates, cached for offline use.
- **Weather**: current conditions, next hours and days (Open-Meteo).
- **World clock** and time-zone conversion, fully offline.
- **Flight status** with an offline route map and live position.
- **Wikipedia** summaries with picture and key facts from Wikidata.
- **Dictionary** definitions from Wiktionary, in the interface language.
- **Notes**: a floating Markdown editor with live formatting (<kbd>Alt</kbd>+<kbd>N</kbd>),
  plain `.md` files searchable from the launcher, and a 30-day "recently deleted" list.
- **Snippets**: saved text or code, found by name and copied with <kbd>Enter</kbd>.
- **Settings view** in the launcher: every option of `config.toml` editable in place, saved
  instantly with the file's comments preserved; language, hotkey and most options apply live.
- **Localisation** in the 24 official EU languages, following the Windows display language,
  with English keywords always accepted.
- **Self-installing executable**: one UAC prompt installs Lumen into `Program Files`, adds a
  Start menu shortcut and an entry in *Settings → Apps*, and registers the index service;
  `--install` and `--uninstall [--quiet]` command-line options.
- Tray icon, launch at sign-in, single instance, and a draggable window that remembers its
  position.
- Logs in `%LOCALAPPDATA%\Lumen\logs` and `%ProgramData%\Lumen\logs`, one per start with the
  previous kept as `*.old.log`.
- CI workflow running `cargo fmt`, `cargo clippy` (pedantic) and `cargo test`.

[Unreleased]: https://github.com/Videatur/Lumen/compare/v0.5.1...HEAD
[0.1.0]: https://github.com/Videatur/Lumen/releases/tag/v0.1.0
[0.2.0]: https://github.com/Videatur/Lumen/releases/tag/v0.2.0
[0.3.0]: https://github.com/Videatur/Lumen/releases/tag/v0.3.0
[0.3.1]: https://github.com/Videatur/Lumen/releases/tag/v0.3.1
[0.3.2]: https://github.com/Videatur/Lumen/releases/tag/v0.3.2
[0.4.0]: https://github.com/Videatur/Lumen/releases/tag/v0.4.0
[0.5.0]: https://github.com/Videatur/Lumen/releases/tag/v0.5.0
[0.5.1]: https://github.com/Videatur/Lumen/releases/tag/v0.5.1
[0.5.2]: https://github.com/Videatur/Lumen/releases/tag/v0.5.2
[0.5.3]: https://github.com/Videatur/Lumen/releases/tag/v0.5.3
