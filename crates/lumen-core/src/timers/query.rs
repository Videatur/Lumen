//! Reads timers and alarms written in words, in the active language and in
//! English: "timer 5 min pasta", "1h30 timer", "sveglia alle 7:30",
//! "alarm 7pm gym", and the fields of the window ("25:00", "6:45 palestra").

use super::{MAX_TIMER, TimersText, keyword_texts};

/// A length and the words after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerRequest {
    pub duration_ms: i64,
    pub label: String,
}

/// A time of day and the words after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmRequest {
    pub hour: u8,
    pub minute: u8,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Hour,
    Minute,
    Second,
}

impl Unit {
    const fn ms(self) -> f64 {
        match self {
            Self::Hour => 3_600_000.,
            Self::Minute => 60_000.,
            Self::Second => 1000.,
        }
    }

    /// The unit of a number written after one in this unit ("1h30").
    const fn next(previous: Option<Self>) -> Self {
        match previous {
            None | Some(Self::Hour) => Self::Minute,
            Some(Self::Minute | Self::Second) => Self::Second,
        }
    }
}

/// "timer 5 min", "5 min timer", "conto alla rovescia 1h30 pasta".
pub fn timer(raw: &str) -> Option<TimerRequest> {
    let tokens = Tokens::new(raw);
    let rest = tokens
        .without_keyword(|t| command_words(&t.timer))
        .or_else(|| tokens.without_trailing_keyword(|t| command_words(&t.timer)))?;
    duration_tokens(&rest)
}

/// "sveglia 7:30", "sveglia alle 7 palestra", "alarm 7pm".
pub fn alarm(raw: &str) -> Option<AlarmRequest> {
    let tokens = Tokens::new(raw);
    let rest = tokens.without_keyword(|t| command_words(&t.alarm))?;
    time_tokens(&rest)
}

/// The timer field of the window: a length, maybe after "timer".
pub fn duration_field(raw: &str) -> Option<TimerRequest> {
    timer(raw).or_else(|| duration_tokens(&Tokens::new(raw)))
}

/// The alarm field of the window: a time, maybe after "sveglia".
pub fn time_field(raw: &str) -> Option<AlarmRequest> {
    alarm(raw).or_else(|| time_tokens(&Tokens::new(raw)))
}

/// The title and keywords of a command, which start a request.
fn command_words(text: &'static crate::i18n::CommandText) -> impl Iterator<Item = &'static str> {
    std::iter::once(text.title).chain(text.keywords.iter().copied())
}

/// Words as typed and in lower case.
#[derive(Debug, Clone)]
struct Tokens<'a> {
    original: Vec<&'a str>,
    lower: Vec<String>,
}

impl<'a> Tokens<'a> {
    fn new(raw: &'a str) -> Self {
        let original: Vec<&str> = raw.split_whitespace().collect();
        let lower = original.iter().map(|t| t.to_lowercase()).collect();
        Self { original, lower }
    }

    fn slice(&self, from: usize, to: usize) -> Self {
        Self {
            original: self.original[from..to].to_vec(),
            lower: self.lower[from..to].to_vec(),
        }
    }

    fn len(&self) -> usize {
        self.lower.len()
    }

    /// How many words at `at` spell `phrase` (lower case), if they do.
    fn phrase_at(&self, at: usize, phrase: &str) -> Option<usize> {
        let words: Vec<String> = phrase.split_whitespace().map(str::to_lowercase).collect();
        (!words.is_empty()
            && self
                .lower
                .get(at..at + words.len())
                .is_some_and(|w| w == words.as_slice()))
        .then_some(words.len())
    }

    /// The longest of `phrases` at `at`, as a word count.
    fn longest_at<'p>(&self, at: usize, phrases: impl IntoIterator<Item = &'p str>) -> usize {
        phrases
            .into_iter()
            .filter_map(|p| self.phrase_at(at, p))
            .max()
            .unwrap_or(0)
    }

    /// The words after a keyword at the start (in any keyword language).
    fn without_keyword<I>(&self, words: impl Fn(&'static TimersText) -> I) -> Option<Self>
    where
        I: Iterator<Item = &'static str>,
    {
        let n = keyword_texts()
            .map(|t| self.longest_at(0, words(t)))
            .max()
            .unwrap_or(0);
        (n > 0).then(|| self.slice(n, self.len()))
    }

    /// The words before a keyword at the end: "5 min timer".
    fn without_trailing_keyword<I>(&self, words: impl Fn(&'static TimersText) -> I) -> Option<Self>
    where
        I: Iterator<Item = &'static str>,
    {
        (1..self.len()).find_map(|start| {
            let all_rest = keyword_texts()
                .any(|t| words(t).any(|w| self.phrase_at(start, w) == Some(self.len() - start)));
            all_rest.then(|| self.slice(0, start))
        })
    }

    /// The words from `at` on, as typed.
    fn label_from(&self, at: usize) -> String {
        self.original.get(at..).unwrap_or_default().join(" ")
    }
}

/// A number or a word inside one typed word ("1h30" is 1, h, 30).
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Number(f64),
    Word(String),
}

/// The pieces of a word made only of numbers and letters, else `None`.
fn pieces(token: &str) -> Option<Vec<Piece>> {
    let mut out = Vec::new();
    let mut chars = token.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() {
            let mut number = String::new();
            while let Some(&d) = chars.peek() {
                if d.is_ascii_digit() {
                    number.push(d);
                } else if (d == '.' || d == ',') && !number.contains('.') {
                    number.push('.');
                } else {
                    break;
                }
                chars.next();
            }
            out.push(Piece::Number(number.trim_end_matches('.').parse().ok()?));
        } else if c.is_alphabetic() {
            let mut word = String::new();
            while let Some(&l) = chars.peek() {
                if l.is_alphabetic() || l == '.' {
                    word.push(l);
                    chars.next();
                } else {
                    break;
                }
            }
            out.push(Piece::Word(word));
        } else {
            return None;
        }
    }
    Some(out)
}

/// The unit a word names: short symbols in any language, words in the
/// active language and English.
fn unit_of(word: &str) -> Option<Unit> {
    let word = word.trim_end_matches('.');
    match word {
        "h" | "hr" => return Some(Unit::Hour),
        "m" | "min" | "mn" => return Some(Unit::Minute),
        "s" | "sec" => return Some(Unit::Second),
        _ => {}
    }
    let is = |words: &[&str]| words.iter().any(|w| w.trim_end_matches('.') == word);
    keyword_texts().find_map(|t| {
        if is(t.hour_words) {
            Some(Unit::Hour)
        } else if is(t.minute_words) {
            Some(Unit::Minute)
        } else if is(t.second_words) {
            Some(Unit::Second)
        } else {
            None
        }
    })
}

fn is_and(word: &str) -> bool {
    word == "&" || keyword_texts().any(|t| t.and_words.contains(&word))
}

/// `25:00` (minutes and seconds) or `1:30:00`.
fn clock_length(token: &str) -> Option<f64> {
    let parts: Vec<&str> = token.split(':').collect();
    if !parts
        .iter()
        .all(|p| !p.is_empty() && p.len() <= 2 && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let n: Vec<f64> = parts.iter().filter_map(|p| p.parse().ok()).collect();
    match n[..] {
        [m, s] if s < 60. => Some((m * 60. + s) * 1000.),
        [h, m, s] if m < 60. && s < 60. => Some(((h * 60. + m) * 60. + s) * 1000.),
        _ => None,
    }
}

/// A length at the start of `tokens`, then the label. A number without a
/// unit is minutes, or the next smaller unit after one ("1h30").
fn duration_tokens(tokens: &Tokens<'_>) -> Option<TimerRequest> {
    let mut total = 0.;
    let mut last: Option<Unit> = None;
    let mut pending: Option<f64> = None;
    let mut consumed = 0;
    for (i, token) in tokens.lower.iter().enumerate() {
        if token.contains(':') {
            if consumed == 0 {
                total = clock_length(token)?;
                consumed = 1;
            }
            break;
        }
        if consumed > 0 && pending.is_none() && is_and(token) {
            continue;
        }
        let Some(pieces) = pieces(token) else {
            break;
        };
        // Applied to copies: a word that is not all length is the label.
        let (mut t, mut l, mut p) = (total, last, pending);
        let mut fits = !pieces.is_empty();
        for piece in pieces {
            match piece {
                Piece::Number(n) => {
                    if let Some(before) = p.replace(n) {
                        let unit = Unit::next(l);
                        t += before * unit.ms();
                        l = Some(unit);
                    }
                }
                Piece::Word(word) => {
                    if let (Some(n), Some(unit)) = (p.take(), unit_of(&word)) {
                        t += n * unit.ms();
                        l = Some(unit);
                    } else {
                        fits = false;
                        break;
                    }
                }
            }
        }
        if !fits {
            break;
        }
        (total, last, pending) = (t, l, p);
        consumed = i + 1;
    }
    if let Some(n) = pending {
        total += n * Unit::next(last).ms();
    }
    #[allow(clippy::cast_possible_truncation, reason = "checked against MAX_TIMER")]
    let duration_ms = total.round() as i64;
    (consumed > 0 && (1000..=MAX_TIMER).contains(&duration_ms)).then(|| TimerRequest {
        duration_ms,
        label: tokens.label_from(consumed),
    })
}

/// A time of day at the start of `tokens` (after "alle", "at"…), then the
/// label: `7`, `7:30`, `7.30`, `19h30`, `7pm`, `7:30 am`.
fn time_tokens(tokens: &Tokens<'_>) -> Option<AlarmRequest> {
    let skip = keyword_texts()
        .map(|t| tokens.longest_at(0, t.at_words.iter().copied()))
        .max()
        .unwrap_or(0);
    let token = tokens.lower.get(skip)?;
    // "7:30-kor" (Hungarian): a suffix after a hyphen.
    let token = token.split_once('-').map_or(token.as_str(), |(t, _)| t);
    let (clock, mut meridiem) = split_meridiem(token);
    let mut consumed = skip + 1;
    if meridiem.is_none()
        && let Some(next) = tokens.lower.get(consumed)
        && let (rest, Some(m)) = split_meridiem(next)
        && rest.is_empty()
    {
        meridiem = Some(m);
        consumed += 1;
    }
    let (hour, minute) = clock.split_once([':', '.', 'h']).unwrap_or((clock, "0"));
    let minute = if minute.is_empty() { "0" } else { minute };
    let digits = |s: &str| !s.is_empty() && s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(hour) || !digits(minute) {
        return None;
    }
    let (mut hour, minute): (u8, u8) = (hour.parse().ok()?, minute.parse().ok()?);
    match meridiem {
        Some(pm) if (1..=12).contains(&hour) => hour = hour % 12 + if pm { 12 } else { 0 },
        Some(_) => return None,
        None => {}
    }
    (hour < 24 && minute < 60).then(|| AlarmRequest {
        hour,
        minute,
        label: tokens.label_from(consumed),
    })
}

/// `7pm` is `("7", Some(true))`; `am` alone is `("", Some(false))`.
fn split_meridiem(token: &str) -> (&str, Option<bool>) {
    for (suffix, pm) in [("a.m.", false), ("p.m.", true), ("am", false), ("pm", true)] {
        if let Some(rest) = token.strip_suffix(suffix) {
            return (rest, Some(pm));
        }
    }
    (token, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    const MIN: i64 = 60_000;

    fn t(raw: &str) -> Option<(i64, String)> {
        timer(raw).map(|r| (r.duration_ms, r.label))
    }

    fn a(raw: &str) -> Option<(u8, u8, String)> {
        alarm(raw).map(|r| (r.hour, r.minute, r.label))
    }

    #[test]
    fn timers_in_italian_and_english() {
        let _it = scoped(Lang::It);
        assert_eq!(t("timer 5"), Some((5 * MIN, String::new())));
        assert_eq!(t("timer 5 min Pasta"), Some((5 * MIN, "Pasta".into())));
        assert_eq!(t("Timer 5 minuti"), Some((5 * MIN, String::new())));
        assert_eq!(t("timer 1h30"), Some((90 * MIN, String::new())));
        assert_eq!(
            t("timer 1 ora e 30 minuti tè"),
            Some((90 * MIN, "tè".into()))
        );
        assert_eq!(t("timer 1,5 ore"), Some((90 * MIN, String::new())));
        assert_eq!(t("timer 90s"), Some((90_000, String::new())));
        assert_eq!(t("timer 2m30"), Some((150_000, String::new())));
        assert_eq!(
            t("timer 25:00 pomodoro"),
            Some((25 * MIN, "pomodoro".into()))
        );
        assert_eq!(t("timer 1:30:00"), Some((90 * MIN, String::new())));
        assert_eq!(t("conto alla rovescia 10"), Some((10 * MIN, String::new())));
        assert_eq!(t("5 min timer"), Some((5 * MIN, String::new())));
        assert_eq!(t("timer 3 minutes"), Some((3 * MIN, String::new())));
        assert_eq!(t("countdown 45 seconds"), Some((45_000, String::new())));
        assert_eq!(t("timer"), None);
        assert_eq!(t("timer pasta"), None);
        assert_eq!(t("timer 0"), None);
        assert_eq!(t("timer 200 h"), None);
        assert_eq!(t("timeriso 5"), None);
    }

    #[test]
    fn alarms_in_italian_and_english() {
        let _it = scoped(Lang::It);
        assert_eq!(a("sveglia 7:30"), Some((7, 30, String::new())));
        assert_eq!(
            a("Sveglia alle 7 Palestra"),
            Some((7, 0, "Palestra".into()))
        );
        assert_eq!(a("sveglia per le 6.45"), Some((6, 45, String::new())));
        assert_eq!(a("sveglia 19h30"), Some((19, 30, String::new())));
        assert_eq!(a("allarme 23:59"), Some((23, 59, String::new())));
        assert_eq!(a("alarm 7pm"), Some((19, 0, String::new())));
        assert_eq!(a("alarm at 7:30 am gym"), Some((7, 30, "gym".into())));
        assert_eq!(a("alarm 12 am"), Some((0, 0, String::new())));
        assert_eq!(a("wake me up at 6"), Some((6, 0, String::new())));
        assert_eq!(a("sveglia 24:00"), None);
        assert_eq!(a("sveglia 7:60"), None);
        assert_eq!(a("sveglia 13pm"), None);
        assert_eq!(a("sveglia"), None);
        assert_eq!(a("sveglia domani"), None);
    }

    #[test]
    fn other_languages() {
        let _de = scoped(Lang::De);
        assert_eq!(t("timer 10 minuten"), Some((10 * MIN, String::new())));
        assert_eq!(t("kurzzeitwecker 2 std."), Some((120 * MIN, String::new())));
        assert_eq!(a("wecker um 6:15"), Some((6, 15, String::new())));
        let _fr = scoped(Lang::Fr);
        assert_eq!(
            t("minuteur 1 heure et 5 minutes"),
            Some((65 * MIN, String::new()))
        );
        assert_eq!(a("réveil à 7h"), Some((7, 0, String::new())));
        let _hu = scoped(Lang::Hu);
        assert_eq!(a("ébresztő 7:30-kor"), Some((7, 30, String::new())));
    }

    #[test]
    fn window_fields() {
        let _it = scoped(Lang::It);
        let d = duration_field("25 pomodoro").unwrap();
        assert_eq!((d.duration_ms, d.label.as_str()), (25 * MIN, "pomodoro"));
        assert_eq!(duration_field("timer 3").unwrap().duration_ms, 3 * MIN);
        assert_eq!(duration_field("ciao"), None);
        let time = time_field("6:45 palestra").unwrap();
        assert_eq!(
            (time.hour, time.minute, time.label.as_str()),
            (6, 45, "palestra")
        );
        assert_eq!(time_field("sveglia alle 8").unwrap().hour, 8);
        assert_eq!(time_field("ciao"), None);
    }
}
