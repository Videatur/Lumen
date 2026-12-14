//! Games of the Xbox app (PC Game Pass, GDK titles), installed in
//! `<drive>:\XboxGames\<game>\Content` with a `MicrosoftGame.config`
//! describing the package and its executables.

/// What `MicrosoftGame.config` says about a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XboxConfig {
    /// `Identity/@Name`, the package name.
    pub identity_name: String,
    /// `Identity/@Publisher`, the publisher's distinguished name.
    pub publisher: String,
    /// `ShellVisuals/@DefaultDisplayName`, unless it is a resource reference.
    pub display_name: Option<String>,
    /// `Id` of the executable to start (the first one for PC).
    pub executable_id: String,
}

/// Reads a `MicrosoftGame.config`; `None` if it lacks what is needed to
/// start the game.
pub fn parse_config(xml: &str) -> Option<XboxConfig> {
    let doc = roxmltree::Document::parse(xml.trim_start_matches('\u{feff}')).ok()?;
    let root = doc.root_element();
    let child = |name: &str| root.descendants().find(|n| n.has_tag_name(name));
    let identity = child("Identity")?;
    let identity_name = identity.attribute("Name")?.trim().to_owned();
    let publisher = identity.attribute("Publisher")?.trim().to_owned();
    let display_name = child("ShellVisuals")
        .and_then(|v| v.attribute("DefaultDisplayName"))
        .map(str::trim)
        .filter(|n| !n.is_empty() && !n.starts_with("ms-resource:"))
        .map(str::to_owned);
    let executables: Vec<_> = root
        .descendants()
        .filter(|n| n.has_tag_name("Executable"))
        .collect();
    let executable = executables
        .iter()
        .find(|e| {
            e.attribute("TargetDeviceFamily")
                .is_none_or(|f| f.eq_ignore_ascii_case("PC"))
        })
        .or_else(|| executables.first())?;
    let executable_id = executable.attribute("Id")?.trim().to_owned();
    let valid = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    if !valid(&identity_name) || !valid(&executable_id) || publisher.is_empty() {
        return None;
    }
    Some(XboxConfig {
        identity_name,
        publisher,
        display_name,
        executable_id,
    })
}

/// `shell:AppsFolder\<family name>!<id>`, which starts the game.
pub fn apps_folder_id(family_name: &str, executable_id: &str) -> String {
    format!("{family_name}!{executable_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Game configVersion="1">
  <!-- comment -->
  <Identity Name="Xbox360BackwardCompatibil.PrimaryConkerLiveReloade"
            Publisher="CN=92ADE8CC-2A9A-4DF3-9BAF-18AF498CAA12"
            Version="2611.2023.502.0" />
  <ShellVisuals DefaultDisplayName="Conker: Live and Reloaded" PublisherDisplayName="x"/>
  <ExecutableList>
    <Executable Name="Console\Game.exe" Id="Console" TargetDeviceFamily="Scarlett"/>
    <Executable Name="EmuMenu\EmuMenu.exe" Id="App" TargetDeviceFamily="PC"/>
  </ExecutableList>
</Game>"#;

    #[test]
    fn reads_identity_name_and_pc_executable() {
        let config = parse_config(CONFIG).unwrap();
        assert_eq!(
            config.identity_name,
            "Xbox360BackwardCompatibil.PrimaryConkerLiveReloade"
        );
        assert_eq!(config.publisher, "CN=92ADE8CC-2A9A-4DF3-9BAF-18AF498CAA12");
        assert_eq!(
            config.display_name.as_deref(),
            Some("Conker: Live and Reloaded")
        );
        assert_eq!(config.executable_id, "App");
        assert_eq!(
            apps_folder_id("Pkg_ksqcvrsvwz2jp", &config.executable_id),
            "Pkg_ksqcvrsvwz2jp!App"
        );
    }

    #[test]
    fn resource_names_and_missing_parts() {
        let resource = CONFIG.replace("Conker: Live and Reloaded", "ms-resource:DisplayName");
        assert_eq!(parse_config(&resource).unwrap().display_name, None);
        let no_exe = CONFIG.replace("Executable ", "Other ");
        assert!(parse_config(&no_exe).is_none());
        let bad_id = CONFIG.replace("Id=\"App\"", "Id=\"A pp\"");
        assert!(parse_config(&bad_id).is_none());
        assert!(parse_config("<Game>").is_none());
    }
}
