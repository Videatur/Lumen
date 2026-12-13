//! Installed-application discovery through the shell's `AppsFolder`
//! (`shell:AppsFolder`), the same list the Start menu shows. It covers
//! classic Win32 programs (Start-menu shortcuts) and packaged MSIX/UWP apps.

use std::path::PathBuf;

use lumen_core::Result;
use lumen_core::platform::{AppDiscovery, AppEntry};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SHGetKnownFolderPath, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::core::GUID;

use crate::com::{ComGuard, ShellItems, display_name, take_co_string, win_err};

/// Entries that are not really "apps" a launcher should offer.
const NOISE: [&str; 4] = ["uninstall", "disinstall", "readme", "leggimi"];
const DOC_EXTENSIONS: [&str; 6] = [".txt", ".chm", ".pdf", ".htm", ".html", ".rtf"];

/// Finds applications through the shell's `AppsFolder`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ShellAppDiscovery;

impl AppDiscovery for ShellAppDiscovery {
    fn discover(&self) -> Result<Vec<AppEntry>> {
        let _com = ComGuard::apartment()?;
        // SAFETY: COM is initialised on this thread and the GUID is a
        // valid known-folder id.
        let folder: IShellItem =
            unsafe { SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) }
                .map_err(|e| win_err("SHGetKnownFolderItem(AppsFolder)", &e))?;
        // SAFETY: `folder` is a live shell item; BHID_EnumItems yields IEnumShellItems.
        let children: IEnumShellItems = unsafe { folder.BindToHandler(None, &BHID_EnumItems) }
            .map_err(|e| win_err("BindToHandler(EnumItems)", &e))?;

        let apps: Vec<AppEntry> = ShellItems(children)
            .filter_map(|item| to_entry(&item))
            .collect();
        log::info!("discovered {} applications", apps.len());
        Ok(apps)
    }
}

fn to_entry(item: &IShellItem) -> Option<AppEntry> {
    let name = display_name(item, SIGDN_NORMALDISPLAY)?;
    let launch_id = display_name(item, SIGDN_PARENTRELATIVEPARSING)?;
    let lower_name = name.to_lowercase();
    let lower_id = launch_id.to_lowercase();
    if NOISE.iter().any(|n| lower_name.contains(n))
        || DOC_EXTENSIONS.iter().any(|ext| lower_id.ends_with(ext))
    {
        return None;
    }
    let path = resolve_path(&launch_id);
    Some(AppEntry {
        name,
        launch_id,
        path,
    })
}

/// Win32 entries are either absolute paths or `{KNOWNFOLDERID}\relative`;
/// packaged apps are `AppUserModelIDs` and have no path.
fn resolve_path(launch_id: &str) -> Option<PathBuf> {
    let candidate = PathBuf::from(launch_id);
    if candidate.is_absolute() {
        return Some(candidate);
    }
    let rest = launch_id.strip_prefix('{')?;
    let (guid, relative) = rest.split_once("}\\")?;
    let guid = GUID::try_from(guid).ok()?;
    // SAFETY: `guid` lives for the call; the returned string is ours.
    let base = unsafe { SHGetKnownFolderPath(&raw const guid, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: SHGetKnownFolderPath allocates with CoTaskMemAlloc.
    let base = unsafe { take_co_string(base) }?;
    Some(PathBuf::from(base).join(relative))
}
