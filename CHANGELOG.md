# Changelog

All notable changes to Lumen are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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

## [0.3.1]

### Changed

- Weather now use gzip compressed as only option for retrive data

## [0.3.0]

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

## [0.2.0]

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

[Unreleased]: https://github.com/Videatur/Lumen/compare/v0.3.2...HEAD
[0.1.0]: https://github.com/Videatur/Lumen/releases/tag/v0.1.0
[0.2.0]: https://github.com/Videatur/Lumen/releases/tag/v0.2.0
[0.3.0]: https://github.com/Videatur/Lumen/releases/tag/v0.3.0
[0.3.1]: https://github.com/Videatur/Lumen/releases/tag/v0.3.1
[0.3.2]: https://github.com/Videatur/Lumen/releases/tag/v0.3.2
