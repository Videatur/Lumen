//! Reads `AllSystemSettings_{GUID}.xml`, the search index of the Settings app.
//!
//! Two layouts exist: newer files name the page and groups of an entry in
//! `<Path><Node Type="Page|Group|Setting">`, older ones in
//! `<Path><PageID>`, `<GroupID>` and `<SettingID>`. Both are read.

use super::{Glyph, IconFont};

/// The prefix of the Settings app's own strings. Other entries (legacy
/// Control Panel tasks, Windows Security pages) are skipped.
const SETTINGS_RESOURCE: &str = "@{windows?ms-resource://Windows.UI.SettingsAppThreshold/";

/// One `<SearchableContent>` of the Settings app, before its strings are
/// resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEntry {
    /// `<Filename>`, stable across languages (`AAA_SettingsPageClipboard`).
    pub id: String,
    /// Indirect string of the title (`<Description>`).
    pub title_ref: String,
    /// Indirect strings of the keywords (`<HighKeywords>`, `<Keywords>`).
    pub keyword_refs: Vec<String>,
    /// Page the entry is on (`SettingsPageClipboard`).
    pub page: String,
    /// 0 for the page itself, 1 for a group of settings, 2 for a setting.
    pub depth: u8,
    pub glyph: Option<Glyph>,
}

impl RawEntry {
    /// Every indirect string of the entry.
    pub fn refs(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.title_ref.as_str()).chain(self.keyword_refs.iter().map(String::as_str))
    }
}

/// The Settings app's entries of the index, in file order. Entries that
/// belong to a feature being switched off are skipped: Windows ships
/// variants of some entries (`…-2`) for features still being rolled out,
/// and recent builds have them on.
pub fn parse(xml: &str) -> crate::Result<Vec<RawEntry>> {
    let document = roxmltree::Document::parse(xml)
        .map_err(|err| crate::Error::Platform(format!("settings index: {err}")))?;
    let root = document.root_element();
    if !root.has_tag_name("PCSettings") {
        return Err(crate::Error::Platform(format!(
            "settings index: unexpected root <{}>",
            root.tag_name().name()
        )));
    }
    Ok(root
        .children()
        .filter(|n| n.has_tag_name("SearchableContent"))
        .filter(|n| feature_enabled(*n))
        .filter_map(entry)
        .collect())
}

/// `IncludeWithFeature="X"` entries are kept unless X names a state with a
/// feature off (`KeywordsCleanupOffRemoveActionWordsOn`);
/// `ExcludeWithFeature` entries are what shows while X is off: skipped.
fn feature_enabled(node: roxmltree::Node<'_, '_>) -> bool {
    if node.attribute("ExcludeWithFeature").is_some() {
        return false;
    }
    node.attribute("IncludeWithFeature")
        .is_none_or(|feature| !names_feature_off(feature))
}

/// Whether `feature` contains "Off" as a word of its `CamelCase` name.
fn names_feature_off(feature: &str) -> bool {
    feature.match_indices("Off").any(|(at, _)| {
        feature[at + 3..]
            .chars()
            .next()
            .is_none_or(|c| c.is_ascii_uppercase())
    })
}

fn child<'a, 'input>(
    node: roxmltree::Node<'a, 'input>,
    name: &str,
) -> Option<roxmltree::Node<'a, 'input>> {
    node.children().find(|n| n.has_tag_name(name))
}

fn text<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(node, name)?
        .text()
        .map(str::trim)
        .filter(|t| !t.is_empty())
}

fn entry(node: roxmltree::Node<'_, '_>) -> Option<RawEntry> {
    let info = child(node, "SettingInformation")?;
    let title_ref = text(info, "Description")?;
    if !title_ref.starts_with(SETTINGS_RESOURCE) {
        return None;
    }
    let application = child(node, "ApplicationInformation");
    // Entries opened by a command line rather than a page.
    if application.is_some_and(|a| child(a, "DeepLink").is_some()) {
        return None;
    }
    let path = child(child(node, "SettingIdentity")?, "SettingPaths")
        .and_then(|paths| child(paths, "Path"))?;
    let (page, depth) = page_and_depth(path)?;
    let keyword_refs = ["HighKeywords", "Keywords"]
        .iter()
        .filter_map(|name| text(info, name))
        .filter(|r| r.starts_with(SETTINGS_RESOURCE))
        .map(str::to_owned)
        .collect();
    let glyph = application.and_then(|a| {
        Some(Glyph {
            ch: text(a, "Glyph")?.chars().next()?,
            font: IconFont::from_family(text(a, "FontFamily")?)?,
        })
    });
    Some(RawEntry {
        id: text(node, "Filename")?.to_owned(),
        title_ref: title_ref.to_owned(),
        keyword_refs,
        page: page.to_owned(),
        depth,
        glyph,
    })
}

fn page_and_depth<'a>(path: roxmltree::Node<'a, '_>) -> Option<(&'a str, u8)> {
    if let Some(page) = text(path, "PageID") {
        let depth = if child(path, "SettingID").is_some() {
            2
        } else {
            u8::from(child(path, "GroupID").is_some())
        };
        return Some((page, depth));
    }
    let mut page = None;
    let mut depth = 0;
    for node in path.children().filter(|n| n.has_tag_name("Node")) {
        let value = node.text().map(str::trim).filter(|t| !t.is_empty());
        match node.attribute("Type") {
            Some("Page") if page.is_none() => page = value,
            Some("Group") => depth = depth.max(1),
            Some("Setting") => depth = 2,
            _ => {}
        }
    }
    Some((page?, depth))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A few entries in both layouts, with the cases to skip.
    pub(in crate::system_settings) const SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<PCSettings>
  <SearchableContent>
    <Filename>AAA_SettingsGroupClipboardHistory</Filename>
    <ApplicationInformation>
      <FontFamily>Settings Fluent Icons</FontFamily>
      <Glyph>&#xE81C;</Glyph>
      <FontFilePath>%WINDIR%\SystemResources\SettingsIcons.ttf</FontFilePath>
    </ApplicationInformation>
    <SettingIdentity>
      <SettingPaths>
        <Path>
          <Node Type="Page">SettingsPageClipboard</Node>
          <Node Type="Group">SettingsGroupClipboardHistory</Node>
        </Path>
      </SettingPaths>
    </SettingIdentity>
    <SettingInformation>
      <Description>@{windows?ms-resource://Windows.UI.SettingsAppThreshold/SearchResources/SettingsGroupClipboardHistory/Description}</Description>
    </SettingInformation>
  </SearchableContent>
  <SearchableContent IncludeWithFeature="KeywordsCleanupOnRemoveActionWordsOn">
    <Filename>AAA_SettingsGroupClipboardHistory-2</Filename>
    <ApplicationInformation />
    <SettingIdentity>
      <SettingPaths>
        <Path>
          <PageID>SettingsPageClipboard</PageID>
          <SettingID>SettingsGroupClipboardHistory-2</SettingID>
        </Path>
      </SettingPaths>
    </SettingIdentity>
    <SettingInformation>
      <Description>@{windows?ms-resource://Windows.UI.SettingsAppThreshold/SearchResources/SettingsGroupClipboardHistory-2/Description}</Description>
      <HighKeywords>@{windows?ms-resource://Windows.UI.SettingsAppThreshold/SearchResources/SettingsGroupClipboardHistory-2/HighKeywords}</HighKeywords>
    </SettingInformation>
  </SearchableContent>
  <SearchableContent>
    <Filename>AAA_SettingsPageClipboard</Filename>
    <ApplicationInformation>
      <FontFamily>Segoe Fluent Icons</FontFamily>
      <Glyph>&#xF0E3;</Glyph>
    </ApplicationInformation>
    <SettingIdentity>
      <SettingPaths>
        <Path>
          <Node Type="Page">SettingsPageClipboard</Node>
        </Path>
      </SettingPaths>
    </SettingIdentity>
    <SettingInformation>
      <Description>@{windows?ms-resource://Windows.UI.SettingsAppThreshold/SearchResources/SettingsPageClipboard/Description}</Description>
      <HighKeywords>@{windows?ms-resource://Windows.UI.SettingsAppThreshold/SearchResources/SettingsPageClipboard/HighKeywords}</HighKeywords>
    </SettingInformation>
  </SearchableContent>
  <SearchableContent IncludeWithFeature="KeywordsCleanupOffRemoveActionWordsOn">
    <Filename>AAA_SettingsPageClipboard-3</Filename>
    <SettingIdentity><SettingPaths><Path><Node Type="Page">SettingsPageClipboard</Node></Path></SettingPaths></SettingIdentity>
    <SettingInformation>
      <Description>@{windows?ms-resource://Windows.UI.SettingsAppThreshold/SearchResources/SettingsPageClipboard-3/Description}</Description>
    </SettingInformation>
  </SearchableContent>
  <SearchableContent ExcludeWithFeature="SettingsKeywordsCleanup">
    <Filename>AAA_SettingsPageClipboard-4</Filename>
    <SettingIdentity><SettingPaths><Path><Node Type="Page">SettingsPageClipboard</Node></Path></SettingPaths></SettingIdentity>
    <SettingInformation>
      <Description>@{windows?ms-resource://Windows.UI.SettingsAppThreshold/SearchResources/SettingsPageClipboard-4/Description}</Description>
    </SettingInformation>
  </SearchableContent>
  <SearchableContent>
    <Filename>AAA_SettingsPageNowhere</Filename>
    <SettingIdentity><SettingPaths><Path><Node Type="Page">SettingsPageNowhere</Node></Path></SettingPaths></SettingIdentity>
    <SettingInformation>
      <Description>@{windows?ms-resource://Windows.UI.SettingsAppThreshold/SearchResources/SettingsPageNowhere/Description}</Description>
    </SettingInformation>
  </SearchableContent>
  <SearchableContent>
    <Filename>Defender_AccountProtection</Filename>
    <ApplicationInformation>
      <DeepLink>AccountProtection</DeepLink>
    </ApplicationInformation>
    <SettingIdentity>
      <PageID>{6E6DDBCB-9C89-434B-A994-D5F22239523B}</PageID>
    </SettingIdentity>
    <SettingInformation>
      <Description>@{Microsoft.SecHealthUI_8wekyb3d8bbwe?ms-resource://Microsoft.SecHealthUI/Resources/AccountTileMenuEntryAndTitle}</Description>
    </SettingInformation>
  </SearchableContent>
  <SearchableContent>
    <Filename>Classic_{030C20F0-E20B-417A-B7AD-CEC6EE955CD3}</Filename>
    <ApplicationInformation>
      <DeepLink>%windir%\system32\rundll32.exe shell32.dll,Control_RunDLL cscui.dll</DeepLink>
    </ApplicationInformation>
    <SettingIdentity>
      <PageID>{9C73F5E5-7AE7-4E32-A8E8-8D23B85255BF}</PageID>
    </SettingIdentity>
    <SettingInformation>
      <Description>@shell32.dll,-24202</Description>
    </SettingInformation>
  </SearchableContent>
</PCSettings>
"#;

    #[test]
    fn reads_both_layouts_and_skips_the_rest() {
        let entries = parse(SAMPLE).unwrap();
        let ids: Vec<_> = entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "AAA_SettingsGroupClipboardHistory",
                "AAA_SettingsGroupClipboardHistory-2",
                "AAA_SettingsPageClipboard",
                "AAA_SettingsPageNowhere",
            ]
        );
        let group = &entries[0];
        assert_eq!(group.page, "SettingsPageClipboard");
        assert_eq!(group.depth, 1);
        assert!(group.keyword_refs.is_empty());
        assert_eq!(
            group.glyph,
            Some(Glyph {
                ch: '\u{E81C}',
                font: IconFont::Settings
            })
        );
        let setting = &entries[1];
        assert_eq!(setting.page, "SettingsPageClipboard");
        assert_eq!(setting.depth, 2);
        assert_eq!(setting.glyph, None);
        let page = &entries[2];
        assert_eq!(page.depth, 0);
        assert_eq!(page.refs().count(), 2);
        assert!(page.keyword_refs[0].ends_with("SettingsPageClipboard/HighKeywords}"));
    }

    #[test]
    fn feature_names() {
        assert!(names_feature_off("KeywordsCleanupOffRemoveActionWordsOn"));
        assert!(names_feature_off("SettingsL3SearchOff"));
        assert!(!names_feature_off("KeywordsCleanupOnRemoveActionWordsOn"));
        assert!(!names_feature_off("OfflineFiles"));
    }

    #[test]
    fn bad_input_is_an_error() {
        assert!(parse("<nope").is_err());
        assert!(parse("<Other/>").is_err());
        assert!(parse("<PCSettings/>").unwrap().is_empty());
    }
}
