//! EA app (and Origin before it): every game it installs keeps a
//! `__Installer\installerdata.xml` in its folder, with its names, the
//! content ids the EA app starts it by and its executable.
//!
//! The EA app's own list of games (`%ProgramData%\EA Desktop\…\IS`) is
//! encrypted with a key made from the hardware, so the platform layer
//! finds the game folders in the registry instead (see
//! `lumen-windows/src/games.rs`) and reads this file in each.
//!
//! Games start through the EA app: `origin2://game/launch?offerIds=<ids>`.

use std::path::{Path, PathBuf};

/// What `installerdata.xml` says about a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EaManifest {
    /// The title in the asked language, else in English, else the first.
    pub name: String,
    /// The English title, when it is not [`Self::name`].
    pub english_name: Option<String>,
    /// The content (offer) ids of the game, in their order, without repeats.
    pub content_ids: Vec<String>,
    /// The executable, relative to the game's folder.
    pub executable: Option<PathBuf>,
}

impl EaManifest {
    /// `origin2://game/launch?offerIds=…`: the EA app starts the game.
    pub fn launch_uri(&self) -> String {
        format!(
            "origin2://game/launch?offerIds={}",
            self.content_ids.join(",")
        )
    }
}

/// Reads an `installerdata.xml`; `None` if it does not parse or names no
/// title or content id. `lang` is the interface language (`it`), matched
/// against the title locales (`it_IT`).
pub fn parse_installer_data(xml: &str, lang: &str) -> Option<EaManifest> {
    let doc = roxmltree::Document::parse(xml.trim_start_matches('\u{feff}')).ok()?;
    let root = doc.root_element();

    let mut content_ids: Vec<String> = Vec::new();
    for node in root.descendants().filter(|n| n.has_tag_name("contentID")) {
        let id = node.text().unwrap_or_default().trim();
        if is_content_id(id) && !content_ids.iter().any(|c| c == id) {
            content_ids.push(id.to_owned());
        }
    }
    if content_ids.is_empty() {
        return None;
    }

    // Recent manifests: `<gameTitles><gameTitle locale="en_US">`; older
    // ones: `<localeInfo locale="en_US"><title>`.
    let mut titles: Vec<(String, String)> = Vec::new();
    for node in root.descendants() {
        let title = if node.has_tag_name("gameTitle") {
            node.text()
        } else if node.has_tag_name("localeInfo") {
            node.children()
                .find(|c| c.has_tag_name("title"))
                .and_then(|t| t.text())
        } else {
            continue;
        };
        let title = title.unwrap_or_default().trim();
        if !title.is_empty() && !title.contains(['\0', '\n', '\r']) {
            let locale = node.attribute("locale").unwrap_or_default().trim();
            titles.push((locale.to_owned(), title.to_owned()));
        }
    }
    let in_lang = |code: &str| {
        titles
            .iter()
            .find(|(locale, _)| {
                locale
                    .split(['_', '-'])
                    .next()
                    .is_some_and(|l| l.eq_ignore_ascii_case(code))
            })
            .map(|(_, t)| t.clone())
    };
    let english = in_lang("en");
    let name = in_lang(lang)
        .or_else(|| english.clone())
        .or_else(|| titles.first().map(|(_, t)| t.clone()))?;
    let english_name = english.filter(|e| *e != name);

    // The first launcher that is not a trial.
    let executable = root
        .descendants()
        .filter(|n| n.has_tag_name("launcher"))
        .filter(|l| {
            l.children()
                .find(|c| c.has_tag_name("trial"))
                .and_then(|t| t.text())
                .is_none_or(|t| t.trim() != "1")
        })
        .find_map(|l| {
            l.children()
                .find(|c| c.has_tag_name("filePath"))
                .and_then(|p| p.text())
                .and_then(relative_executable)
        });

    Some(EaManifest {
        name,
        english_name,
        content_ids,
        executable,
    })
}

/// A content id: `1010268`, `Origin.OFR.50.0001234`, `OFB-EAST:109552316`.
fn is_content_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}

/// The executable of a launcher's `filePath`, relative to the game's
/// folder: `[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\Game\Install Dir]bin\game.exe`
/// gives `bin\game.exe`. `None` for anything that could leave the folder.
fn relative_executable(file_path: &str) -> Option<PathBuf> {
    let file_path = file_path.trim();
    let relative = match file_path.strip_prefix('[') {
        Some(rest) => &rest[rest.find(']')? + 1..],
        None => file_path,
    };
    let relative = relative.trim().replace('/', "\\");
    let normal = relative
        .split('\\')
        .all(|part| !part.is_empty() && part != "." && part != ".." && !part.contains(':'));
    let exe = Path::new(&relative)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    (normal && exe).then(|| PathBuf::from(relative))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECENT: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<DiPManifest version="4.0">
  <buildMetaData><gameVersion version="1.0.70.53023"/></buildMetaData>
  <gameTitles>
    <gameTitle locale="en_US">Battlefield™ 2042</gameTitle>
    <gameTitle locale="it_IT">Battlefield™ 2042 (IT)</gameTitle>
  </gameTitles>
  <contentIDs>
    <contentID>1010268</contentID>
    <contentID>1010271</contentID>
    <contentID>1010268</contentID>
    <contentID>bad id&amp;x=1</contentID>
  </contentIDs>
  <runtime>
    <launcher uid="trial">
      <filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\Battlefield 2042\Install Dir]Trial.exe</filePath>
      <trial>1</trial>
    </launcher>
    <launcher uid="main">
      <filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\Battlefield 2042\Install Dir]BF2042.exe</filePath>
      <parameters></parameters>
      <executeElevated>0</executeElevated>
      <trial>0</trial>
    </launcher>
  </runtime>
</DiPManifest>"#;

    const OLD: &str = r#"<DiPManifest version="2.2">
  <game>
    <metadata>
      <localeInfo locale="en_US"><title>Mass Effect™ 2</title></localeInfo>
      <localeInfo locale="de_DE"><title>Mass Effect™ 2</title></localeInfo>
    </metadata>
    <contentIDs><contentID>Origin.OFR.50.0001234</contentID></contentIDs>
  </game>
  <runtime>
    <launcher><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\BioWare\Mass Effect 2\Path]Binaries\MassEffect2.exe</filePath></launcher>
  </runtime>
</DiPManifest>"#;

    #[test]
    fn recent_manifest() {
        let game = parse_installer_data(RECENT, "it").unwrap();
        assert_eq!(game.name, "Battlefield™ 2042 (IT)");
        assert_eq!(game.english_name.as_deref(), Some("Battlefield™ 2042"));
        assert_eq!(game.content_ids, ["1010268", "1010271"]);
        assert_eq!(game.executable, Some(PathBuf::from("BF2042.exe")));
        assert_eq!(
            game.launch_uri(),
            "origin2://game/launch?offerIds=1010268,1010271"
        );
        let english = parse_installer_data(RECENT, "fr").unwrap();
        assert_eq!(english.name, "Battlefield™ 2042");
        assert_eq!(english.english_name, None);
    }

    #[test]
    fn old_manifest() {
        let game = parse_installer_data(OLD, "it").unwrap();
        assert_eq!(game.name, "Mass Effect™ 2");
        assert_eq!(game.content_ids, ["Origin.OFR.50.0001234"]);
        assert_eq!(
            game.executable,
            Some(PathBuf::from(r"Binaries\MassEffect2.exe"))
        );
    }

    #[test]
    fn refuses_incomplete_manifests() {
        assert!(parse_installer_data("<DiPManifest/>", "it").is_none());
        assert!(parse_installer_data("<", "it").is_none());
        let no_ids = RECENT
            .replace("<contentID>1010268</contentID>", "")
            .replace("<contentID>1010271</contentID>", "");
        assert!(parse_installer_data(&no_ids, "it").is_none());
        let no_title = OLD.replace("<title>Mass Effect™ 2</title>", "");
        assert!(parse_installer_data(&no_title, "it").is_none());
    }

    #[test]
    fn executables_stay_in_the_folder() {
        let exe = |p: &str| relative_executable(p);
        assert_eq!(
            exe("[HKLM\\x\\Install Dir]a/b.EXE"),
            Some(PathBuf::from(r"a\b.EXE"))
        );
        assert_eq!(exe("game.exe"), Some(PathBuf::from("game.exe")));
        assert_eq!(exe("[k]..\\..\\x.exe"), None);
        assert_eq!(exe("[k]C:\\x.exe"), None);
        assert_eq!(exe("[k]\\\\server\\s\\x.exe"), None);
        assert_eq!(exe("[k]readme.txt"), None);
        assert_eq!(exe("[k]a.txt:b.exe"), None);
        assert_eq!(exe("[unterminated"), None);
    }
}
