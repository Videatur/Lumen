//! Epic Games Launcher: one JSON manifest per installed app in
//! `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item`.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde::Deserialize;

/// An installed game read from an `.item` manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpicGame {
    pub name: String,
    pub app_name: String,
    pub install_location: PathBuf,
    /// The executable, relative to [`Self::install_location`].
    pub launch_executable: Option<String>,
    /// `com.epicgames.launcher://apps/…?action=launch&silent=true`.
    pub launch_uri: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifest {
    display_name: String,
    app_name: String,
    catalog_namespace: String,
    catalog_item_id: String,
    #[serde(default)]
    main_game_app_name: Option<String>,
    install_location: String,
    #[serde(default)]
    launch_executable: Option<String>,
    #[serde(default)]
    app_categories: Vec<String>,
    #[serde(default, rename = "bIsIncompleteInstall")]
    incomplete: bool,
}

/// The game of an `.item` manifest; `None` for one that does not parse,
/// is not a game (an engine, a plug-in), is a DLC or is still installing.
pub fn parse_manifest(json: &str) -> Option<EpicGame> {
    let manifest: Manifest = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    let is_game = manifest
        .app_categories
        .iter()
        .any(|c| c.eq_ignore_ascii_case("games"));
    let is_dlc = manifest
        .main_game_app_name
        .as_deref()
        .is_some_and(|main| !main.is_empty() && main != manifest.app_name);
    if !is_game || is_dlc || manifest.incomplete || manifest.display_name.trim().is_empty() {
        return None;
    }
    let launch_uri = format!(
        "com.epicgames.launcher://apps/{}%3A{}%3A{}?action=launch&silent=true",
        encode(&manifest.catalog_namespace),
        encode(&manifest.catalog_item_id),
        encode(&manifest.app_name)
    );
    Some(EpicGame {
        name: manifest.display_name.trim().to_owned(),
        app_name: manifest.app_name,
        install_location: PathBuf::from(manifest.install_location),
        launch_executable: manifest.launch_executable.filter(|e| !e.trim().is_empty()),
        launch_uri,
    })
}

/// Percent-encodes everything but letters, digits and `-_.~`.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = r#"{
        "FormatVersion": 0,
        "bIsIncompleteInstall": false,
        "LaunchExecutable": "FortniteGame/Binaries/Win64/FortniteLauncher.exe",
        "DisplayName": "Fortnite",
        "InstallLocation": "C:\\Program Files\\Epic Games\\Fortnite",
        "CatalogNamespace": "fn",
        "CatalogItemId": "4fe75bbc5a674f4f9b356b5c90567da5",
        "AppName": "Fortnite",
        "AppCategories": ["public", "games", "applications"],
        "MainGameAppName": "Fortnite"
    }"#;

    #[test]
    fn games_with_their_launch_uri() {
        let game = parse_manifest(GAME).unwrap();
        assert_eq!(game.name, "Fortnite");
        assert_eq!(
            game.launch_uri,
            "com.epicgames.launcher://apps/fn%3A4fe75bbc5a674f4f9b356b5c90567da5%3AFortnite?action=launch&silent=true"
        );
        assert_eq!(
            game.install_location,
            PathBuf::from(r"C:\Program Files\Epic Games\Fortnite")
        );
        assert_eq!(
            game.launch_executable.as_deref(),
            Some("FortniteGame/Binaries/Win64/FortniteLauncher.exe")
        );
    }

    #[test]
    fn skips_dlc_engines_and_incomplete_installs() {
        let dlc = GAME.replace(
            "\"MainGameAppName\": \"Fortnite\"",
            "\"MainGameAppName\": \"Other\"",
        );
        assert!(parse_manifest(&dlc).is_none());
        let engine = GAME.replace("\"games\", ", "");
        assert!(parse_manifest(&engine).is_none());
        let installing = GAME.replace(
            "\"bIsIncompleteInstall\": false",
            "\"bIsIncompleteInstall\": true",
        );
        assert!(parse_manifest(&installing).is_none());
        assert!(parse_manifest("{").is_none());
        // Older manifests have no MainGameAppName.
        let old = GAME.replace(",\n        \"MainGameAppName\": \"Fortnite\"", "");
        assert!(parse_manifest(&old).is_some());
    }

    #[test]
    fn encoding() {
        assert_eq!(encode("a b:c/é"), "a%20b%3Ac%2F%C3%A9");
    }
}
