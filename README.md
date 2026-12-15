<div align="center">

<img src="assets/lumen.svg" alt="Lumen logo" width="128" height="128">

# Lumen

**A fast, keyboard-first launcher for Windows 11, inspired by macOS Spotlight and Raycast.**

Written entirely in Rust and rendered on the GPU with [GPUI](https://gpui.rs).

[![CI](https://github.com/Videatur/Lumen/actions/workflows/ci.yml/badge.svg)](https://github.com/Videatur/Lumen/actions/workflows/ci.yml)
[![Rust 2024](https://img.shields.io/badge/rust-2024_edition-f26b2f?logo=rust&logoColor=white)](https://doc.rust-lang.org/edition-guide/rust-2024/)
[![Platform: Windows 11](https://img.shields.io/badge/platform-Windows_11-0078d4?logo=windows11&logoColor=white)](#requirements)
[![UI: GPUI](https://img.shields.io/badge/UI-GPUI-4cc2ff)](https://gpui.rs)
[![Clippy: pedantic](https://img.shields.io/badge/clippy-pedantic-success)](#code-quality)
[![Languages: 24](https://img.shields.io/badge/i18n-24_languages-blueviolet)](#languages)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

[Features](#features) ·
[Installation](#installation) ·
[Usage](#usage) ·
[Configuration](#configuration) ·
[Architecture](#architecture) ·
[Building](#building-from-source)

</div>

---

Press <kbd>Alt</kbd>+<kbd>Space</kbd> and start typing. Lumen finds your apps and games, every
file on your NTFS drives *as you type*, Windows settings, notes and snippets, and answers
questions inline: maths, unit and currency conversions, the weather, the time anywhere in the
world, flight status, stock quotes, Wikipedia summaries, dictionary definitions and
translations. It also keeps a clipboard history, runs timers and alarms, and opens your
favourite sites with quicklinks.

It is a native Win32 + DirectX 11 application with no Electron, no web view and no runtime to
install: one self-contained `lumen.exe` that installs itself.

<p align="center">
  <img src="assets/screenshots/weather.png" alt="Lumen showing the weather forecast for Rome" width="720">
</p>

<table align="center">
  <tr>
    <td align="center"><img src="assets/screenshots/flight.png" alt="Flight status with route map" width="280"><br><sub>Flight status</sub></td>
    <td align="center"><img src="assets/screenshots/currency.png" alt="Currency conversion" width="280"><br><sub>Currency conversion</sub></td>
    <td align="center"><img src="assets/screenshots/clock.png" alt="World clock" width="280"><br><sub>World clock</sub></td>
  </tr>
</table>

## Highlights

- **Instant.** Synchronous providers answer in microseconds on the UI thread; slow work
  (file index, network) runs in the background and stale results are discarded.
- **Every file, in real time.** Like *Everything*, Lumen reads the NTFS master file table
  and follows the USN change journal, so new, renamed and deleted files show up immediately.
- **Smart ranking.** Word-aware matching (prefix, substring, acronyms such as `vsc` →
  Visual Studio Code) combined with *frecency*: what you use often and recently floats up.
- **Speaks your language.** The whole interface and every keyword in the 24 official EU
  languages, picked from Windows, with English keywords always accepted.
- **Local first.** No telemetry, no web-search fallback. Network features use free public
  services, a few with an optional key of your own, and can each be turned off.

## Features

### Search

| Feature | Examples |
|---|---|
| **Applications**: Win32 and Store/MSIX apps from the shell's `AppsFolder` | `code`, `vsc`, `word` |
| **Games** installed with Steam, Epic Games, GOG, Ubisoft Connect, the EA app, Battle.net, Riot, Rockstar Games and the Xbox app, with their own icon; `games` alone lists them all | `last of us`, `games` |
| **Files and folders** on every fixed NTFS drive, with Images, Videos, Music sections | `invoice 2024`, `.psd` |
| **Type and folder filters**: type a kind and press <kbd>Tab</kbd> to turn it into a tag | `pdf` <kbd>Tab</kbd> `report`, `/documents` <kbd>Tab</kbd> |
| **Files by date**: only files modified today, yesterday, this or last week, month or year | `files from yesterday`, `pdf from last week` |
| **File contents** through the Windows Search index | any word inside a document |
| **Windows Settings**: ~1,000 pages and options from the Settings app's own index | `bluetooth`, `night light` |
| **System commands**: lock, sleep, shut down, restart, sign out, empty Recycle Bin | `lock`, `empty bin` |
| **URLs and paths** opened directly | `github.com`, `C:\Windows` |
| **Quicklinks**: 15 built-in sites plus your own; <kbd>Tab</kbd> on a keyword makes it a tag | `google cats`, `youtube` <kbd>Tab</kbd> `lofi` |

### Instant answers

| Feature | Examples |
|---|---|
| **Calculator** powered by [fend](https://github.com/printfn/fend), with a time budget | `2+2`, `sqrt(2)`, `0xff to decimal`, `20% of 80` |
| **Days to a date**: days left until a date or passed since one; a date without a year is the next (or last) one | `days until 16 dec`, `giorni a natale`, `days since 1 jan 2026`, `giorni al 25/12` |
| **Colours**: a swatch and the HEX, RGB, HSL, HSB and OKLCH notations, each one click to copy | `#ff8800`, `rgb(255 136 0)`, `hsl(32, 100%, 50%)` |
| **Unit conversion**, Spotlight-style, with a panel of related units | `7km`, `100°F`, `50 m²`, `7 km in yd` |
| **Currency conversion** with ECB rates, cached for offline use | `7 usd`, `$7`, `100 € in £` |
| **Weather**: current conditions, next hours and days | `weather`, `weather in Denver` |
| **World clock** and time-zone conversion, fully offline | `time in Tokyo`, `8am PST`, `15:00 in Tokyo` |
| **Flight status** with an offline map of the route and live position | `BA251`, `flight LH400` |
| **Stocks**: price, change, the day's chart, ranges, volume and P/E | `AAPL`, `ENI.MI`, `stock apple` |
| **Wikipedia** summary with picture, and key facts from Wikidata at the bottom of the panel | `wiki Bugatti Veyron`, `what is a quasar` |
| **Dictionary** definitions from Wiktionary, in your language | `define house` |
| **Translation** in a side panel, with MyMemory or your Azure AI Translator key | `translate to German` <kbd>Tab</kbd> `good morning` |

### Productivity

- **Notes**: a floating Markdown editor with live formatting and a formatting toolbar.
  <kbd>Alt</kbd>+<kbd>N</kbd> starts a new note, holding the text selected in the program in
  front (opened beside the mouse pointer); the launcher opens the others. Notes are plain `.md`
  files, searchable from Lumen, with a 30-day "recently deleted" list.
- **Clipboard history**: <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> or `clipboard` lists the
  text, images and files copied recently, grouped by day; <kbd>Enter</kbd> pastes the entry
  into the window that was in front. <kbd>Ctrl</kbd>+<kbd>.</kbd> pins an entry (pinned ones
  come first and never expire), <kbd>Ctrl</kbd>+<kbd>P</kbd> shows only text, links, images
  or files. A side panel shows the entry in full with its source app, size and other
  details. Off by default; entries are stored encrypted for your Windows account (DPAPI),
  content marked as private and password managers are never recorded.
- **Pick Color**: `pick color` (or `eyedropper`) freezes the screen and shows a round
  magnifying loupe under the cursor; a click copies the pixel's colour as HEX and shows
  its other notations in the launcher.
- **Timers, stopwatch and alarms** in a floating window (`timer 5 min pasta`,
  `alarm 7pm gym`); they keep running with the window closed and survive a restart.
- **Snippets**: save pieces of text or code, find them by name and copy them with
  <kbd>Enter</kbd>.
- **Settings in the launcher**: every option of `config.toml` is editable in place, saved
  instantly with the file's comments preserved; language, hotkey and most options apply live.

### Windows integration

- **Light and dark appearance**, following the Windows app mode or fixed in the settings.
- **Self-installing**: one UAC prompt installs Lumen into `Program Files`, adds it to the
  Start menu and to *Settings → Apps*, and registers the index service.
- **`Lumen Index` service**: reads the file tables as `LocalSystem` so the launcher itself
  never runs elevated.
- **Tray icon**, **launch at sign-in**, **single instance**, and a **draggable window**
  that remembers where you left it.

## Installation

Lumen is distributed as a single executable that is its own installer.

1. Download `lumen.exe` from the [latest release](https://github.com/Videatur/Lumen/releases/latest),
   or [build it](#building-from-source) with `cargo build --release`.
2. Run `lumen.exe` and accept the single UAC prompt.

The installer:

- copies the executable to `%ProgramFiles%\Lumen` (stopping a running copy when updating);
- registers and starts the **Lumen Index** service;
- creates a *Lumen* shortcut in the Start menu for all users;
- adds an entry to *Settings → Apps → Installed apps* (icon, version, size, Uninstall);
- starts the installed copy, which registers itself to launch at sign-in.

If the executable is identical to the installed one, it just starts the installed copy.
`lumen.exe --install` installs or updates explicitly.

**Uninstall** from *Settings → Apps*, or run `lumen.exe --uninstall [--quiet]`. This removes
the service, the program folder, the shortcut, the Apps entry, the autostart entry and
`%ProgramData%\Lumen` with its logs. Your settings, notes, snippets and timers in
`%APPDATA%\Lumen` are kept.

## Usage

| Key | Action |
|---|---|
| <kbd>Alt</kbd>+<kbd>Space</kbd> | Show or hide Lumen (configurable) |
| <kbd>↑</kbd> <kbd>↓</kbd> / <kbd>Tab</kbd> | Move through the results |
| <kbd>Enter</kbd> | Open the selected result |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd> | Secondary action: show a file in its folder, copy an answer |
| <kbd>Tab</kbd> on a type, folder, date, quicklink or translation | Turn it into a tag |
| <kbd>Esc</kbd> | Clear the search, then hide the window |
| <kbd>Alt</kbd>+<kbd>N</kbd> | New note, with the selected text (configurable); hides the notes window when in front |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> | Show the clipboard history, when enabled (configurable) |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd> | Delete the selected clipboard entry |

The timers window has no shortcut by default; set one in `[timers] hotkey`.
Shut down, restart and sign out ask for a second <kbd>Enter</kbd>. To quit Lumen, search
*Quit Lumen* or use the tray icon.

## Configuration

Settings live in `%APPDATA%\Lumen\config.toml`, created on first start. The easiest way to
change them is from the launcher: search **Settings** → **Lumen Settings**.

```toml
language = "auto"           # "auto" = Windows display language, or "en", "it", "de", ...
appearance = "system"       # "system" = like Windows apps; or "light", "dark"
hotkey = "alt+space"        # e.g. "ctrl+space", "win+shift+k", "f13"
max_results_per_section = 6
hide_on_blur = true
launch_at_startup = true

[file_search]
mode = "auto"               # "auto" = MFT + USN journal; "walk" = folder scan, never elevated
contents = true             # also search inside files (Windows Search)
exclude_dev_folders = false # hide node_modules, .git, target, ...

[weather]
city = "Roma"               # place used by a bare "weather"

[notes]
hotkey = "alt+n"
selected_text = true        # new note from the selected text, beside the pointer

[clipboard]
enabled = false             # off by default
retention = "7d"            # "30m", "8h", "7d" or "30d"

[translate]
azure_key = ""              # optional Azure AI Translator key (empty = MyMemory)
azure_region = ""           # e.g. "westeurope"
```

Every option, with its default, is documented in [`config.example.toml`](config.example.toml).

API keys (`azure_key`, `finnhub_key`, `aerodatabox_key`) can be typed in clear: at the next
start Lumen rewrites them as `"dpapi:…"`, encrypted with DPAPI for your Windows account.
Only your account on this PC can read them back; on another PC, type them again.

### Data and logs

| Path | Contents |
|---|---|
| `%APPDATA%\Lumen` | `config.toml`, notes (`notes\*.md`), `snippets.json`, `timers.json` |
| `%LOCALAPPDATA%\Lumen` | frecency, window positions, caches (exchange rates, Settings index) |
| `%LOCALAPPDATA%\Lumen\clipboard` | `history.bin`, the clipboard history, encrypted with DPAPI |
| `%LOCALAPPDATA%\Lumen\logs` | `lumen.log` |
| `%ProgramData%\Lumen\logs` | `index-service.log` and the logs of elevated runs: `setup.log`, `install.log`, `uninstall.log`, `index-helper.log` (admin-only folder) |

Each start begins a new log and keeps the previous one as `*.old.log`.
Set `RUST_LOG=debug` for more detail.

## Languages

The interface, trigger keywords (`meteo Roma`, `Wetter Berlin`, `définir maison`) and
number and date formats follow the Windows display language. Lumen ships all 24 official
languages of the European Union:

Bulgarian · Croatian · Czech · Danish · Dutch · English · Estonian · Finnish · French ·
German · Greek · Hungarian · Irish · Italian · Latvian · Lithuanian · Maltese · Polish ·
Portuguese · Romanian · Slovak · Slovenian · Spanish · Swedish

English keywords are always accepted, whatever the language. Each language is one typed Rust
table, so a missing string is a compile error rather than a blank label.

## Architecture

```text
crates/
├── lumen-core      Platform-independent, fully unit-tested: result model, search engine,
│                   providers, matcher, file index, calculator, converters, i18n, config
├── lumen-windows   Windows back-end of the core's platform traits (windows-rs):
│                   apps, NTFS/USN, service, installer, hotkey, tray, WinHTTP, ...
└── lumen           The GPUI application: launcher window, notes window, settings views
```

- **Platform traits.** The core talks to the OS only through traits (`AppDiscovery`,
  `FileSearcher`, `ActionExecutor`, ...), so it builds and is tested on any OS and back-ends
  are swappable. `lumen-windows` provides stubs on other platforms.
- **Two speeds of search.** Synchronous providers (apps, commands, calculator, ...) run on
  every keystroke on the UI thread; the file index and network lookups run on background
  threads and refresh the results when ready.
- **Contained `unsafe`.** All `unsafe` code lives in `lumen-windows`; every block carries a
  `// SAFETY:` comment (`clippy::undocumented_unsafe_blocks`) and
  `unsafe_op_in_unsafe_fn` is denied.

### How the file index works

1. **Master file table.** `FSCTL_ENUM_USN_DATA` lists every file of an NTFS volume straight
   from the file-system metadata, in seconds, without opening a single folder.
2. **USN journal.** `FSCTL_READ_USN_JOURNAL` streams creations, deletions, renames and moves
   into the index in real time.
3. **Search.** Lower-cased names live in a single arena; the most selective word is found
   with SIMD `memchr::memmem`, only the candidates are scored, and full paths are rebuilt
   from the parent chain.

Opening a volume requires administrator rights, but the launcher must not run elevated (the
apps it starts would be elevated too). So, like *Everything*, a Windows service
(`LumenIndex`, `LocalSystem`) reads the volumes and streams compact binary events to the
launcher over a local named pipe; the launcher verifies that the pipe's server is the service
process. Without the service, Lumen falls back to an elevated helper (one UAC prompt), and
then to a parallel folder walk.

### Security model

- **Least privilege.** The launcher never runs elevated; only the installer, the uninstaller,
  the fallback index helper and the `LumenIndex` service do.
- **Private pipe.** The service's pipe is readable only by the user Lumen was installed for,
  accepts a limited number of clients, and clients connect without allowing impersonation.
- **Admin-only folders.** The installation folder (from the shell's known folder, not the
  `ProgramFiles` variable) and `%ProgramData%\Lumen\logs` are made admin-only before any
  elevated process writes to them; elevated processes log there, never in the user's
  `%LOCALAPPDATA%`.
- **No DLL planting.** `lumen.exe` loads its DLLs from `System32` only.
- **No remote paths.** Network (UNC), device and mapped network paths are never probed while
  typing, nor followed from game launcher manifests, which are used only when owned by
  `SYSTEM`, the administrators, `TrustedInstaller` or the current user.
- **Strict URLs.** Only well-formed `http`/`https` addresses are opened; request URLs and
  copied or translated text are kept out of the logs.

## Building from source

### Requirements

- Windows 11 (x64)
- [Rust](https://rustup.rs) stable 1.100 or newer (pinned by `rust-toolchain.toml`)
- Visual Studio Build Tools with the **Desktop development with C++** workload (MSVC linker
  and Windows SDK)

```powershell
git clone https://github.com/Videatur/Lumen.git
cd Lumen
cargo run                    # debug build, with a console and logs
cargo build --release        # target\release\lumen.exe, no console
```

A release build started outside `Program Files` runs the installer; a debug build never
installs anything.

### Code quality

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets   # clippy::pedantic, no warnings
cargo test --workspace
```

Tests that need the network or this machine's state are `#[ignore]`d; run them with
`cargo test -p lumen-windows -- --ignored --nocapture`.

## Roadmap

- [ ] Persist the file index on disk for an instant cold start
- [ ] Extensions API
- [ ] Open on the monitor under the cursor, with an opening animation

## Data sources and credits

Lumen relies on these free services and datasets; thanks to everyone who maintains them.

| Feature | Source | Terms |
|---|---|---|
| Weather and geocoding | [Open-Meteo](https://open-meteo.com) (GeoNames) | CC BY 4.0, non-commercial use |
| Exchange rates | [Frankfurter](https://frankfurter.dev) (European Central Bank) | free |
| Wikipedia | [Wikipedia](https://www.wikipedia.org) and [Wikidata](https://www.wikidata.org) | CC BY-SA 4.0 / CC0 |
| Dictionary | [Wiktionary](https://www.wiktionary.org) | CC BY-SA 4.0 |
| Flight positions (fallback) | [adsb.fi](https://adsb.fi) | personal, non-commercial use |
| Airports | [OurAirports](https://ourairports.com/data/) | public domain |
| Flight status (optional key) | [AeroDataBox](https://aerodatabox.com) | your own API key |
| Flight status (`flightstats = true`, default) | public [FlightStats](https://www.flightstats.com) pages | personal use only; their terms forbid automated access |
| Stock quotes and charts | [Yahoo Finance](https://finance.yahoo.com) chart and search endpoints | personal use only; not a documented API |
| P/E (optional key) | [Finnhub](https://finnhub.io) | your own free key, non-commercial use |
| Translation | [MyMemory](https://mymemory.translated.net) | free, daily limit per IP address |
| Translation (optional key) | [Azure AI Translator](https://azure.microsoft.com/products/ai-services/ai-translator) | your own key; free tier of 2 million characters a month |
| US stock symbols | [Nasdaq Trader symbol directory](https://www.nasdaqtrader.com/trader.aspx?id=symboldirdefs) | free |
| Airline codes | [OpenFlights](https://openflights.org/data) | ODbL |
| World map | [Natural Earth](https://www.naturalearthdata.com) | public domain |
| Time zones | IANA tz database via [jiff](https://github.com/BurntSushi/jiff) | public domain |

Built with [GPUI](https://gpui.rs), [windows-rs](https://github.com/microsoft/windows-rs) and
[fend](https://github.com/printfn/fend). The architecture was inspired by
[tourbillon](https://github.com/MystikoLab/tourbillon).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion
in this work by you, as defined in the Apache-2.0 license, shall be dual licensed as above,
without any additional terms or conditions.
