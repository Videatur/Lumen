//! Search inside files, like Spotlight, through the index Windows Search
//! already keeps (PDF, Office documents, text): `Lumen` adds no index of
//! its own, so memory and the speed of the name search are unchanged.
//!
//! This module builds the Windows Search SQL for a query; the platform
//! layer runs it (see [`crate::platform::ContentSearcher`]).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::file_filter::{FileFilter, FileKind, Filters};

/// Shortest query sent to Windows Search, in characters.
pub const MIN_QUERY_CHARS: usize = 3;
/// Words of a query used at most.
const MAX_WORDS: usize = 8;

/// The words of `query` that can be searched for: without the characters
/// that have a meaning in the Windows Search syntax.
fn words(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '@' | '&'))
                .collect::<String>()
        })
        .map(|w| w.trim_matches(['.', '-', '_']).to_owned())
        .filter(|w| !w.is_empty())
        .take(MAX_WORDS)
        .collect()
}

/// The Windows Search SQL that finds up to `limit` files containing every
/// word of `query` (each also as a prefix: `fatt` finds "fattura"), most
/// relevant first, inside the folder of `filters` when it has one; `None`
/// when there is nothing to search or the filter is folders.
pub fn windows_search_sql(query: &str, filters: &Filters, limit: usize) -> Option<String> {
    let words = words(query);
    if words.iter().map(|w| w.chars().count()).sum::<usize>() < MIN_QUERY_CHARS {
        return None;
    }
    let condition = words
        .iter()
        .map(|w| format!("\"{w}*\""))
        .collect::<Vec<_>>()
        .join(" AND ");
    let scope = filters
        .folder
        .as_deref()
        .map_or_else(String::new, scope_url);
    let mut sql = format!(
        "SELECT TOP {limit} System.ItemUrl FROM SystemIndex \
         WHERE SCOPE='file:{scope}' AND CONTAINS(System.Search.Contents, '{condition}')"
    );
    let extensions: Vec<&str> = match filters.kind.as_ref() {
        None => Vec::new(),
        Some(FileFilter::Kind(FileKind::Folders)) => return None,
        Some(FileFilter::Kind(kind)) => kind.extensions().to_vec(),
        Some(FileFilter::Extension(ext)) => vec![ext.as_str()],
    };
    if !extensions.is_empty() {
        let any = extensions
            .iter()
            .filter(|e| e.chars().all(|c| c.is_ascii_alphanumeric()))
            .map(|e| format!("System.FileExtension = '.{e}'"))
            .collect::<Vec<_>>()
            .join(" OR ");
        // Writing to a String cannot fail.
        let _ = write!(sql, " AND ({any})");
    }
    if let Some(range) = filters.modified {
        // Windows Search compares dates in UTC.
        let utc = |s: u32| {
            jiff::Timestamp::from_second(i64::from(s)).map_or_else(
                |_| String::new(),
                |t| t.strftime("%Y-%m-%d %H:%M:%S").to_string(),
            )
        };
        let _ = write!(
            sql,
            " AND System.DateModified >= '{}' AND System.DateModified < '{}'",
            utc(range.from),
            utc(range.to)
        );
    }
    sql.push_str(" ORDER BY System.Search.Rank DESC");
    Some(sql)
}

/// A folder as the URL path of a `SCOPE` (`C:/Users/x`), quotes doubled
/// as in an SQL string. The trailing slash keeps `C:/Users/xy` out of
/// the scope of `C:/Users/x`.
fn scope_url(folder: &Path) -> String {
    let path = folder
        .to_string_lossy()
        .replace('\\', "/")
        .replace('\'', "''");
    format!("{}/", path.trim_end_matches('/'))
}

/// The path of a `System.ItemUrl` (`file:C:/Users/x.pdf`). The display
/// path is translated (`C:\\Utenti`), so it cannot be opened.
pub fn path_of_url(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file:")?;
    let rest = rest.trim_start_matches('/');
    (rest.len() > 2).then(|| PathBuf::from(rest.replace('/', "\\")))
}

/// Whether a file found by its contents is worth showing: not under a
/// hidden tool folder (`.git`, `.cache`) nor an excluded path fragment
/// (lowercase, as in [`crate::config::FileSearchConfig::exclude`]).
pub fn is_wanted(path: &Path, exclude: &[String]) -> bool {
    let lower = path.to_string_lossy().to_lowercase();
    let hidden = path
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
    !hidden && !exclude.iter().any(|e| lower.contains(&e.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql() {
        assert_eq!(
            windows_search_sql("fattura enel", &Filters::default(), 10).unwrap(),
            "SELECT TOP 10 System.ItemUrl FROM SystemIndex WHERE SCOPE='file:' \
             AND CONTAINS(System.Search.Contents, '\"fattura*\" AND \"enel*\"') \
             ORDER BY System.Search.Rank DESC"
        );
    }

    #[test]
    fn no_injection() {
        let sql = windows_search_sql("it's \"x\" OR 1=1 --", &Filters::default(), 5).unwrap();
        assert!(
            sql.contains("'\"its*\" AND \"x*\" AND \"OR*\" AND \"11*\"'"),
            "{sql}"
        );
        assert_eq!(sql.matches('\'').count(), 4, "{sql}");
    }

    fn kind(filter: FileFilter) -> Filters {
        Filters {
            kind: Some(filter),
            folder: None,
            ..Filters::default()
        }
    }

    #[test]
    fn modification_dates() {
        let filters = Filters {
            modified: Some(crate::file_date::DateRange {
                from: 1_765_324_800,
                to: 1_765_411_200,
            }),
            ..Filters::default()
        };
        let sql = windows_search_sql("contratto", &filters, 5).unwrap();
        assert!(
            sql.contains(
                "AND System.DateModified >= '2025-12-10 00:00:00' \
                 AND System.DateModified < '2025-12-11 00:00:00' ORDER"
            ),
            "{sql}"
        );
    }

    #[test]
    fn folder_scope() {
        let filters = Filters {
            kind: None,
            folder: Some(PathBuf::from(r"C:\Users\mario\Dario's\")),
            ..Filters::default()
        };
        let sql = windows_search_sql("contratto", &filters, 5).unwrap();
        assert!(
            sql.contains("SCOPE='file:C:/Users/mario/Dario''s/' AND"),
            "{sql}"
        );
    }

    #[test]
    fn filters() {
        let pdf = FileFilter::Extension("pdf".into());
        assert!(
            windows_search_sql("contratto", &kind(pdf), 5)
                .unwrap()
                .contains("AND (System.FileExtension = '.pdf') ORDER")
        );
        let docs = FileFilter::Kind(FileKind::Documents);
        assert!(
            windows_search_sql("contratto", &kind(docs), 5)
                .unwrap()
                .contains("System.FileExtension = '.pdf' OR System.FileExtension = '.doc' OR")
        );
        let folders = FileFilter::Kind(FileKind::Folders);
        assert_eq!(windows_search_sql("contratto", &kind(folders), 5), None);
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "splits Windows paths")]
    fn urls_and_exclusions() {
        assert_eq!(
            path_of_url("file:C:/Users/mario/Downloads/a b.pdf"),
            Some(PathBuf::from(r"C:\Users\mario\Downloads\a b.pdf"))
        );
        assert_eq!(path_of_url("mapi://x"), None);
        let exclude = vec![r"\appdata\local\temp\".to_owned()];
        assert!(is_wanted(
            Path::new(r"C:\Users\m\Documents\a.pdf"),
            &exclude
        ));
        assert!(!is_wanted(
            Path::new(r"C:\Users\m\.codex\x\LICENSE.txt"),
            &exclude
        ));
        assert!(!is_wanted(
            Path::new(r"C:\Users\m\AppData\Local\Temp\a.txt"),
            &exclude
        ));
        assert!(is_wanted(Path::new(r"C:\Users\m\.notes.txt"), &exclude));
    }

    #[test]
    fn too_short() {
        assert_eq!(windows_search_sql("ab", &Filters::default(), 5), None);
        assert_eq!(windows_search_sql("\"' *", &Filters::default(), 5), None);
        assert!(windows_search_sql("a b c", &Filters::default(), 5).is_some());
    }
}
