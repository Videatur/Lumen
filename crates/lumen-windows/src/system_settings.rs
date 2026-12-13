//! The pages and settings of the Settings app, read from its search index.
//!
//! `%WINDIR%\ImmersiveControlPanel\Settings` holds one
//! `AllSystemSettings_{GUID}.xml` per kind of device. The largest is used:
//! it is the desktop one, with the most entries and the newer layout
//! (every file has the same format, so any of them would parse). Its
//! strings are indirect (`@{windows?ms-resource://…}`) and are resolved
//! with `SHLoadIndirectString` in the user's display language, in parallel
//! (about 4 ms each, ~3 400 of them). The result is cached in
//! `%LOCALAPPDATA%\Lumen\settings_index.json` under a key made of the
//! Windows build, the display languages and the XML file's size and date,
//! so later starts only read the cache.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use lumen_core::platform::SettingsCatalog;
use lumen_core::system_settings::{self, SettingEntry, SettingsCache};
use lumen_core::{Error, Result};
use rayon::prelude::*;
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::core::{HSTRING, w};

/// Reads the Settings app's index, through the cache at `cache_path`.
#[derive(Debug, Clone)]
pub struct WindowsSettingsCatalog {
    cache_path: Option<PathBuf>,
}

impl WindowsSettingsCatalog {
    /// A catalog caching the parsed index in `cache_path`, if given.
    pub fn new(cache_path: Option<PathBuf>) -> Self {
        Self { cache_path }
    }
}

impl SettingsCatalog for WindowsSettingsCatalog {
    fn load(&self) -> Result<Vec<SettingEntry>> {
        let xml_path = index_file()?;
        let key = cache_key(&xml_path)?;
        if let Some(path) = &self.cache_path
            && let Some(entries) = SettingsCache::load(path, &key)
        {
            log::info!("settings index read from {}", path.display());
            return Ok(entries);
        }
        let started = Instant::now();
        let xml = std::fs::read_to_string(&xml_path)
            .map_err(|err| Error::Platform(format!("{}: {err}", xml_path.display())))?;
        let raw = system_settings::parse(xml.trim_start_matches('\u{feff}'))?;
        drop(xml);
        let parsed = started.elapsed();
        // Only the strings of entries that can be opened.
        let mut refs: Vec<String> = raw
            .iter()
            .filter(|e| system_settings::page_uri(&e.page).is_some())
            .flat_map(system_settings::RawEntry::refs)
            .map(str::to_owned)
            .collect();
        refs.sort_unstable();
        refs.dedup();
        let wanted = refs.len();
        let resolving = Instant::now();
        let resolved: HashMap<String, String> = refs
            .into_par_iter()
            .filter_map(|r| {
                let text = load_indirect_string(&r)?;
                Some((r, text))
            })
            .collect();
        let resolve_time = resolving.elapsed();
        let failed = wanted - resolved.len();
        let (entries, report) = system_settings::build(raw, |r| resolved.get(r).cloned());
        log::info!(
            "settings index built from {} in {:.0?} (parse {parsed:.0?}, {} strings resolved in {resolve_time:.0?}, {failed} without text): {} entries, {} duplicates merged, {} without title",
            xml_path.display(),
            started.elapsed(),
            resolved.len(),
            entries.len(),
            report.duplicates,
            report.unresolved,
        );
        if !report.unmapped_pages.is_empty() {
            log::info!(
                "settings pages without an ms-settings URI (skipped): {}",
                report.unmapped_pages.join(", ")
            );
        }
        if let Some(path) = &self.cache_path
            && let Err(err) = SettingsCache::save(path, &key, &entries)
        {
            log::warn!("cannot cache the settings index: {err}");
        }
        Ok(entries)
    }
}

/// `%WINDIR%`.
fn windows_dir() -> PathBuf {
    std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("windir"))
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
}

/// The private icon font of the Settings app, if present.
pub fn settings_icons_font() -> PathBuf {
    windows_dir().join(system_settings::SETTINGS_ICONS_FONT)
}

/// The largest `AllSystemSettings_*.xml`.
fn index_file() -> Result<PathBuf> {
    let dir = windows_dir().join(r"ImmersiveControlPanel\Settings");
    let entries = std::fs::read_dir(&dir)
        .map_err(|err| Error::Platform(format!("{}: {err}", dir.display())))?;
    entries
        .filter_map(std::result::Result::ok)
        .filter(|e| {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("allsystemsettings_")
                && path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("xml"))
        })
        .filter_map(|e| Some((e.metadata().ok()?.len(), e.path())))
        .max()
        .map(|(_, path)| path)
        .ok_or_else(|| Error::Platform(format!("no settings index in {}", dir.display())))
}

/// What the resolved strings depend on: the Windows build, the display
/// languages and the index file.
fn cache_key(xml: &Path) -> Result<String> {
    let meta = std::fs::metadata(xml)
        .map_err(|err| Error::Platform(format!("{}: {err}", xml.display())))?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let file = xml
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    Ok(format!(
        "v{}|{}|{}|{file}|{}|{modified}",
        SettingsCache::FORMAT,
        windows_build(),
        crate::locale::display_languages().join(","),
        meta.len(),
    ))
}

/// `26100.2605`: build and update revision.
fn windows_build() -> String {
    const KEY: windows::core::PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let mut build = [0u16; 16];
    #[allow(clippy::cast_possible_truncation, reason = "a small buffer")]
    let mut size = size_of_val(&build) as u32;
    // SAFETY: `build` is writable for `size` bytes.
    let ok = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            KEY,
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(build.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    }
    .is_ok();
    let build = if ok {
        let len = build.iter().position(|&c| c == 0).unwrap_or(build.len());
        String::from_utf16_lossy(&build[..len])
    } else {
        "?".to_owned()
    };
    let mut revision = 0u32;
    let mut size = 4u32;
    // SAFETY: `revision` is a writable DWORD.
    let _ = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            KEY,
            w!("UBR"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut revision).cast()),
            Some(&raw mut size),
        )
    };
    format!("{build}.{revision}")
}

/// The text of an indirect string, in the user's display language.
fn load_indirect_string(source: &str) -> Option<String> {
    let mut buffer = vec![0u16; 4096];
    // SAFETY: the source is a null-terminated wide string and the buffer
    // is writable for its whole length.
    unsafe { SHLoadIndirectString(&HSTRING::from(source), &mut buffer, None) }.ok()?;
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..len]);
    // On failure some versions hand the source back.
    (!text.is_empty() && !text.starts_with("@{")).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the real index of this PC, bypassing the cache.
    /// `cargo test -p lumen-windows system_settings -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the Settings app of this PC (about 3 s)"]
    fn loads_this_pcs_settings() {
        let started = Instant::now();
        let entries = WindowsSettingsCatalog::new(None).load().unwrap();
        println!("{} entries in {:.0?}", entries.len(), started.elapsed());
        assert!(entries.len() > 300, "{}", entries.len());
        assert!(entries.iter().any(|e| e.uri == "ms-settings:clipboard"));
        let index = system_settings::SettingsIndex::default();
        index.replace(entries);
        println!("heap ≈ {} KB", index.heap_size() / 1024);
        for query in ["app", "appunti", "avvio", "predefinite", "bluetooth"] {
            let mut found = index.search(&lumen_core::matcher::Query::parse(query).unwrap());
            found.sort_by_key(|(_, s)| std::cmp::Reverse(*s));
            println!("{query}:");
            for (entry, score) in found.iter().take(6) {
                println!(
                    "  {score:4} {} — {} [{}]",
                    entry.title,
                    entry.uri,
                    entry.page.as_deref().unwrap_or("")
                );
            }
        }
    }
}
