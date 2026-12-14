//! Steam's library: `steamapps\libraryfolders.vdf` lists the library
//! folders, and each holds one `steamapps\appmanifest_<appid>.acf` per
//! installed app.

use std::path::{Path, PathBuf};

use super::vdf::{self, Vdf};

/// An app found in an `appmanifest_*.acf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamApp {
    pub app_id: u32,
    /// The English name ("The Last of Us™ Part I").
    pub name: String,
    /// The folder below `steamapps\common`.
    pub install_dir: String,
}

/// `StateFlags` bit of an app whose files are all on disk.
const FULLY_INSTALLED: u64 = 4;

/// Steam's own tools and runtimes, installed like games.
const TOOL_APP_IDS: [u32; 9] = [
    228_980,   // Steamworks Common Redistributables
    1_070_560, // Steam Linux Runtime
    1_391_110, // Steam Linux Runtime - Soldier
    1_628_350, // Steam Linux Runtime - Sniper
    250_820,   // SteamVR
    1_493_710, // Proton Experimental
    1_826_330, // Proton EasyAntiCheat Runtime
    1_161_040, // Proton BattlEye Runtime
    1_887_720, // Proton 7.0
];

/// The library folders of `libraryfolders.vdf`, in file order. Reads the
/// current format (`"0" { "path" "…" }`) and the old one (`"1" "D:\…"`).
pub fn library_folders(text: &str) -> Vec<PathBuf> {
    let Ok(doc) = vdf::parse(text) else {
        return Vec::new();
    };
    let Some(root) = doc.get("libraryfolders") else {
        return Vec::new();
    };
    root.pairs()
        .iter()
        .filter(|(key, _)| key.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|(_, value)| match value {
            Vdf::Text(path) => Some(path.as_str()),
            Vdf::Block(_) => value.str("path"),
        })
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .collect()
}

/// The game described by an `appmanifest_*.acf`; `None` for a file that
/// does not parse, an app not fully installed, or one of Steam's tools.
pub fn app_manifest(text: &str) -> Option<SteamApp> {
    let doc = vdf::parse(text).ok()?;
    let state = doc.get("AppState")?;
    let app_id: u32 = state.str("appid")?.trim().parse().ok()?;
    let name = state.str("name")?.trim().to_owned();
    let install_dir = state.str("installdir")?.trim().to_owned();
    if let Some(flags) = state.str("StateFlags")
        && flags
            .trim()
            .parse::<u64>()
            .is_ok_and(|f| f & FULLY_INSTALLED == 0)
    {
        return None;
    }
    if name.is_empty() || install_dir.is_empty() || is_tool(app_id, &name) {
        return None;
    }
    Some(SteamApp {
        app_id,
        name,
        install_dir,
    })
}

/// Steam's redistributables, runtimes and `SteamVR`.
fn is_tool(app_id: u32, name: &str) -> bool {
    if TOOL_APP_IDS.contains(&app_id) {
        return true;
    }
    let lower = name.to_lowercase();
    let proton = lower.strip_prefix("proton").is_some_and(|rest| {
        rest.is_empty()
            || rest.starts_with([' ', '-'])
            || rest.starts_with(|c: char| c.is_ascii_digit())
    });
    proton
        || lower.starts_with("steamworks")
        || lower.starts_with("steam linux runtime")
        || lower.starts_with("steamvr")
}

/// Where the app's files are: `<library>\steamapps\common\<installdir>`.
pub fn install_path(library: &Path, app: &SteamApp) -> PathBuf {
    library
        .join("steamapps")
        .join("common")
        .join(&app.install_dir)
}

/// What starts the game through Steam.
pub fn launch_uri(app_id: u32) -> String {
    format!("steam://rungameid/{app_id}")
}

/// The app id of a `steam://rungameid/<id>` link, as Steam names the
/// Start menu shortcuts of its games.
pub fn app_id_of_uri(uri: &str) -> Option<u32> {
    let rest = uri
        .get(..18)?
        .eq_ignore_ascii_case("steam://rungameid/")
        .then(|| &uri[18..])?;
    rest.trim_end_matches('/').parse().ok()
}

/// `c:/program files (x86)/steam` (as Steam writes `SteamPath`) as a
/// Windows path.
pub fn normalize_path(path: &str) -> PathBuf {
    PathBuf::from(path.trim().replace('/', "\\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARIES: &str = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"228980"		"157925367"
			"1374490"		"57298862158"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"apps"
		{
			"230410"		"55734858184"
		}
	}
}
"#;

    const MANIFEST: &str = r#""AppState"
{
	"appid"		"1888930"
	"Universe"		"1"
	"LauncherPath"		"C:\\Program Files (x86)\\Steam\\steam.exe"
	"name"		"The Last of Us™ Part I"
	"StateFlags"		"4"
	"installdir"		"The Last of Us Part I"
	"InstalledDepots"
	{
		"1888931"
		{
			"manifest"		"123"
		}
	}
}
"#;

    #[test]
    fn libraries_in_both_formats() {
        assert_eq!(
            library_folders(LIBRARIES),
            [
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\SteamLibrary")
            ]
        );
        let old = "\"LibraryFolders\"\n{\n\"TimeNextStatsReport\" \"1\"\n\"ContentStatsID\" \"2\"\n\"1\" \"E:\\\\Games\\\\Steam\"\n}";
        assert_eq!(library_folders(old), [PathBuf::from(r"E:\Games\Steam")]);
        assert!(library_folders("garbage {").is_empty());
    }

    #[test]
    fn manifests() {
        let app = app_manifest(MANIFEST).unwrap();
        assert_eq!(app.app_id, 1_888_930);
        assert_eq!(app.name, "The Last of Us™ Part I");
        assert_eq!(
            install_path(Path::new(r"D:\SteamLibrary"), &app),
            PathBuf::from(r"D:\SteamLibrary\steamapps\common\The Last of Us Part I")
        );
        // Updating (4 | 2) is still installed; downloading (1026) is not.
        assert!(app_manifest(&MANIFEST.replace("\"4\"", "\"6\"")).is_some());
        assert!(app_manifest(&MANIFEST.replace("\"4\"", "\"1026\"")).is_none());
    }

    #[test]
    fn tools_are_not_games() {
        let tool = |id: &str, name: &str| {
            app_manifest(
                &MANIFEST
                    .replace("1888930", id)
                    .replace("The Last of Us™ Part I", name),
            )
        };
        assert!(tool("228980", "Steamworks Common Redistributables").is_none());
        assert!(tool("1", "Proton 8.0").is_none());
        assert!(tool("2", "Proton Experimental").is_none());
        assert!(tool("3", "Steam Linux Runtime 3.0 (sniper)").is_none());
        assert!(tool("4", "SteamVR").is_none());
        assert!(tool("5", "Protonaut").is_some());
    }

    #[test]
    fn uris_and_paths() {
        assert_eq!(launch_uri(230_410), "steam://rungameid/230410");
        assert_eq!(app_id_of_uri("steam://rungameid/230410"), Some(230_410));
        assert_eq!(app_id_of_uri("STEAM://RunGameId/7/"), Some(7));
        assert_eq!(app_id_of_uri("steam://open/games"), None);
        assert_eq!(app_id_of_uri("steam:"), None);
        assert_eq!(
            normalize_path("c:/program files (x86)/steam"),
            PathBuf::from(r"c:\program files (x86)\steam")
        );
    }
}
