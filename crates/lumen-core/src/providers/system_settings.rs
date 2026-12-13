//! Pages and options of the Windows Settings app.

use super::Provider;
use crate::matcher::Query;
use crate::system_settings::SettingsIndex;
use crate::{Action, ItemKind, SearchItem, i18n};

/// Pages and settings of the Windows Settings app, found by title and
/// keywords. Empty until the platform layer has loaded the index.
#[derive(Debug, Clone)]
pub struct SystemSettingsProvider {
    index: SettingsIndex,
}

impl SystemSettingsProvider {
    /// A provider searching `index`.
    pub fn new(index: SettingsIndex) -> Self {
        Self { index }
    }
}

impl Provider for SystemSettingsProvider {
    fn name(&self) -> &'static str {
        "system-settings"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let subtitle = i18n::t().system_settings.subtitle;
        out.extend(
            self.index
                .search(query)
                .into_iter()
                .map(|(entry, score)| SearchItem {
                    id: format!("setting:{}", entry.id),
                    title: entry.title,
                    subtitle: subtitle.to_owned(),
                    kind: ItemKind::Setting,
                    action: Action::OpenSetting(entry.uri),
                    secondary_action: None,
                    score,
                }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};
    use crate::system_settings::SettingEntry;

    #[test]
    fn items_open_the_page() {
        let _it = scoped(Lang::It);
        let index = SettingsIndex::default();
        index.replace(vec![SettingEntry {
            id: "AAA_SettingsPageClipboard".into(),
            title: "Impostazioni Appunti".into(),
            keywords: vec!["clipboard history".into()],
            uri: "ms-settings:clipboard".into(),
            page: None,
            glyph: None,
        }]);
        let mut out = Vec::new();
        SystemSettingsProvider::new(index).search(&Query::parse("appunti").unwrap(), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "setting:AAA_SettingsPageClipboard");
        assert_eq!(out[0].subtitle, "Impostazioni di sistema");
        assert_eq!(out[0].kind, ItemKind::Setting);
        assert_eq!(
            out[0].action,
            Action::OpenSetting("ms-settings:clipboard".into())
        );
    }
}
