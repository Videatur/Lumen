//! Word-aware text matching.
//!
//! A scattered subsequence match ("Data Anal" matching "VLC meDiA plAyer
//! ... cAche fiLes") looks clever but returns noise in a launcher. Instead,
//! a candidate matches only if the whole query, or every query word, is
//! found as a substring, or if the query is an acronym of the candidate's
//! words. Matches at word starts and at the beginning of the name score
//! higher; shorter names win ties.

/// A parsed user query, built once per keystroke and shared by all providers.
#[derive(Debug, Clone)]
pub struct Query<'a> {
    /// The text as typed.
    pub raw: &'a str,
    /// The text without surrounding whitespace. Never empty.
    pub text: &'a str,
    /// Lower-case text with runs of whitespace collapsed to one space.
    pub lower: String,
    /// Lower-case words.
    pub terms: Vec<String>,
}

impl<'a> Query<'a> {
    /// Returns `None` for an empty or blank query.
    pub fn parse(raw: &'a str) -> Option<Self> {
        let text = raw.trim();
        if text.is_empty() {
            return None;
        }
        let terms: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        Some(Self {
            raw,
            text,
            lower: terms.join(" "),
            terms,
        })
    }

    /// The longest word, the most selective needle for a substring scan.
    pub fn longest_term(&self) -> &str {
        self.terms
            .iter()
            .max_by_key(|t| t.len())
            .map_or("", String::as_str)
    }
}

const EXACT: u32 = 1000;
const PREFIX: u32 = 900;
const PHRASE_AT_WORD: u32 = 800;
const PHRASE: u32 = 650;
const ACRONYM: u32 = 520;
const ALL_TERMS_BASE: u32 = 300;
const TERM_AT_WORD: u32 = 150;
const TERM_INSIDE: u32 = 80;

fn is_word_start(text: &str, byte_pos: usize) -> bool {
    text[..byte_pos]
        .chars()
        .next_back()
        .is_none_or(|c| !c.is_alphanumeric())
}

/// Finds `needle` in `haystack`, preferring an occurrence at a word start.
/// Returns `Some(true)` for a word-start match, `Some(false)` otherwise.
fn find(haystack: &str, needle: &str) -> Option<bool> {
    let mut found = false;
    for (pos, _) in haystack.match_indices(needle) {
        if is_word_start(haystack, pos) {
            return Some(true);
        }
        found = true;
    }
    found.then_some(false)
}

fn initials(text: &str) -> String {
    text.char_indices()
        .filter(|&(i, c)| c.is_alphanumeric() && is_word_start(text, i))
        .map(|(_, c)| c)
        .collect()
}

/// Scores an already lower-cased candidate. `None` means no match.
pub fn score_lower(query: &Query<'_>, candidate: &str) -> Option<u32> {
    let q = query.lower.as_str();
    let base = if candidate == q {
        EXACT
    } else if candidate.starts_with(q) {
        PREFIX
    } else if let Some(at_word) = find(candidate, q) {
        if at_word { PHRASE_AT_WORD } else { PHRASE }
    } else if query.terms.len() == 1 && q.chars().count() >= 2 && initials(candidate).starts_with(q)
    {
        ACRONYM
    } else if query.terms.len() > 1 {
        let mut sum = 0;
        for term in &query.terms {
            sum += if find(candidate, term)? {
                TERM_AT_WORD
            } else {
                TERM_INSIDE
            };
        }
        #[allow(clippy::cast_possible_truncation, reason = "a query has few words")]
        let terms = query.terms.len() as u32;
        ALL_TERMS_BASE + sum / terms
    } else {
        return None;
    };
    #[allow(clippy::cast_possible_truncation, reason = "clamped to 200")]
    let length_penalty = candidate.chars().count().min(200) as u32 / 2;
    Some(base.saturating_sub(length_penalty).max(1))
}

/// Scores `candidate` (any case) against the query.
pub fn score(query: &Query<'_>, candidate: &str) -> Option<u32> {
    score_lower(query, &candidate.to_lowercase())
}

/// Best score among several candidate strings (a name and its aliases).
pub fn best_score<'s>(
    query: &Query<'_>,
    candidates: impl IntoIterator<Item = &'s str>,
) -> Option<u32> {
    candidates.into_iter().filter_map(|c| score(query, c)).max()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(query: &str, candidate: &str) -> Option<u32> {
        score(&Query::parse(query).unwrap(), candidate)
    }

    #[test]
    fn blank_query_is_none() {
        assert!(Query::parse("   ").is_none());
    }

    #[test]
    fn rejects_scattered_matches() {
        // The case from the first test on a real PC.
        assert_eq!(
            s(
                "Data Anal",
                "VLC media player - reset preferences and cache files"
            ),
            None
        );
        assert_eq!(s("Data Anal", "Tainted Grail The Fall of Avalon"), None);
        assert!(
            s(
                "Data Anal",
                "Mukherjee S. - Data Analytics with C# - 2026.pdf"
            )
            .is_some()
        );
    }

    #[test]
    fn ordering() {
        let exact = s("paint", "Paint").unwrap();
        let prefix = s("note", "Notepad").unwrap();
        let word = s("code", "Visual Studio Code").unwrap();
        let inside = s("pad", "Notepad").unwrap();
        assert!(exact > prefix && prefix > word && word > inside);
    }

    #[test]
    fn words_in_any_order() {
        assert!(s("analytics data", "Data Analytics with C#").is_some());
        assert_eq!(s("analytics python", "Data Analytics with C#"), None);
    }

    #[test]
    fn acronyms() {
        assert!(s("vsc", "Visual Studio Code").is_some());
        assert_eq!(s("x", "Visual Studio Code"), None);
    }

    #[test]
    fn shorter_wins_ties() {
        assert!(s("note", "Notepad").unwrap() > s("note", "Notepad++ Portable Edition").unwrap());
    }

    #[test]
    fn case_and_unicode() {
        assert!(s("CITTÀ", "La città.docx").is_some());
        assert_eq!(Query::parse(" a  b ").unwrap().lower, "a b");
    }
}
