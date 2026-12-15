//! Days until or since a date, answered inline like a calculation:
//! "days until 16 dec" = 1 day, "giorni al 25 dicembre", "giorni a natale",
//! "giorni dal 1 gennaio", "days since 2026-01-01".
//!
//! A date without a year is the next one for "until" (a day already gone
//! this year means next year's) and the last one for "since". Words are
//! accepted in the active language and in English, like every keyword.

mod text;

use jiff::civil::Date;

pub use text::{DaysText, of, text};

use crate::i18n::{self, Lang};

/// The id of the result row.
pub const DAYS_ID: &str = "days";

/// Whether the date is to come or gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Until,
    Since,
}

/// The answer to a question about days.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaysAnswer {
    pub direction: Direction,
    pub date: Date,
    /// Days from today to the date; negative when it is gone.
    pub days: i32,
}

impl DaysAnswer {
    /// The answer in the active language: "1 giorno", "3 giorni fa", "Oggi".
    pub fn result(&self) -> String {
        let text = text();
        let signed = match self.direction {
            Direction::Until => self.days,
            Direction::Since => -self.days,
        };
        if signed == 0 {
            return i18n::t().today.to_owned();
        }
        let count = count(text, self.days.unsigned_abs());
        if signed > 0 {
            count
        } else if self.days < 0 {
            i18n::fill(text.ago, count)
        } else {
            i18n::fill(text.ahead, count)
        }
    }

    /// The number of days alone, to copy.
    pub fn value(&self) -> String {
        self.days.unsigned_abs().to_string()
    }

    /// The question with the full date: "Giorni a mercoledì 16 dicembre 2026".
    pub fn question(&self) -> String {
        let text = text();
        let title = match self.direction {
            Direction::Until => text.until_title,
            Direction::Since => text.since_title,
        };
        i18n::fill(title, long_date(text, self.date))
    }
}

/// "1 giorno", "1.234 giorni".
fn count(text: &DaysText, days: u32) -> String {
    let unit = if i18n::plural_is_one(i18n::lang(), f64::from(days)) {
        text.day_one
    } else {
        text.day_other
    };
    format!("{} {unit}", i18n::format_integer(u64::from(days)))
}

fn long_date(text: &DaysText, date: Date) -> String {
    let weekday =
        i18n::t().weekdays[usize::from(date.weekday().to_sunday_zero_offset().unsigned_abs()) % 7];
    let weekday = if text.lowercase_weekday {
        weekday.to_lowercase()
    } else {
        weekday.to_owned()
    };
    let month = text.months[usize::from(date.month().unsigned_abs()).saturating_sub(1) % 12][0];
    text.date
        .replace("{w}", &weekday)
        .replace("{d}", &date.day().to_string())
        .replace("{m}", month)
        .replace("{y}", &date.year().to_string())
}

/// Answers `query` if it asks how many days are left until a date, or
/// have passed since one, counting from today in the system time zone.
pub fn answer(query: &str) -> Option<DaysAnswer> {
    // Cheap test first: every phrase has a word for "days".
    if query.len() < 6 {
        return None;
    }
    answer_on(query, jiff::ZonedDateTime::now().date())
}

/// [`answer`], counting from `today`.
pub fn answer_on(query: &str, today: Date) -> Option<DaysAnswer> {
    let query = query.trim().trim_end_matches('?').trim().to_lowercase();
    let (direction, date_text, words) = split(&query)?;
    let (date, explicit_year) = parse_date(date_text, words)?;
    let date = if explicit_year {
        date
    } else {
        roll(date, today, direction)?
    };
    let days = today.until(date).ok()?.get_days();
    Some(DaysAnswer {
        direction,
        date,
        days,
    })
}

/// The languages whose words are understood: the active one and English.
fn languages() -> impl Iterator<Item = &'static DaysText> {
    let active = of(i18n::lang());
    let english = of(Lang::En).filter(|en| !active.is_some_and(|a| std::ptr::eq(*en, a)));
    active.into_iter().chain(english)
}

/// The direction, the date text and the language of a question.
fn split(query: &str) -> Option<(Direction, &str, &'static DaysText)> {
    for words in languages() {
        for (direction, heads, links) in [
            (Direction::Until, words.until_heads, words.until_links),
            (Direction::Since, words.since_heads, words.since_links),
        ] {
            for head in longest_first(heads) {
                let Some(rest) = strip_word(query, head) else {
                    continue;
                };
                for link in longest_first(links) {
                    if let Some(date) = strip_word(rest, link)
                        && !date.is_empty()
                    {
                        return Some((direction, date, words));
                    }
                }
            }
        }
    }
    None
}

fn longest_first(words: &'static [&'static str]) -> Vec<&'static str> {
    let mut words = words.to_vec();
    words.sort_by_key(|w| std::cmp::Reverse(w.len()));
    words
}

/// `text` without the leading `word`, which must end at a space (or be
/// elided with an apostrophe: `all'epifania`).
fn strip_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(word)?;
    if word.ends_with(['\'', '’']) {
        return Some(rest.trim_start());
    }
    let trimmed = rest.trim_start();
    (trimmed.len() < rest.len()).then_some(trimmed)
}

/// A date from "16 dec", "dec 16th", "16 dicembre 2027", "16/12",
/// "2027-12-16" or a named day ("natale"); whether a year was given.
fn parse_date(text: &str, words: &DaysText) -> Option<(Date, bool)> {
    let text = text.replace('’', "'");
    let mut text = text.trim();
    for filler in words.fillers.iter().filter(|f| f.ends_with('\'')) {
        if let Some(rest) = text.strip_prefix(filler) {
            text = rest.trim_start();
        }
    }
    if let Some(date) = holiday(text, words) {
        return Some(date);
    }
    if let Some(date) = numeric(text) {
        return Some(date);
    }

    let (mut day, mut month, mut year) = (None, None, None);
    for token in text.split([' ', ',']).filter(|t| !t.is_empty()) {
        if words.fillers.contains(&token) {
            continue;
        }
        if let Some(n) = number(token) {
            if n > 31 {
                if year.is_some() {
                    return None;
                }
                year = Some(i16::try_from(n).ok().filter(|y| *y >= 1000)?);
            } else if day.is_none() {
                day = Some(i8::try_from(n).ok()?);
            } else {
                return None;
            }
            continue;
        }
        if month.is_some() {
            return None;
        }
        month = Some(month_of(token.trim_end_matches('.'), words)?);
    }
    let date = Date::new(year.unwrap_or(2000), month?, day?).ok()?;
    Some((date, year.is_some()))
}

/// A day number with its ordinal mark: "16", "16th", "1°", "1er", "16.".
fn number(token: &str) -> Option<u32> {
    let digits = token.trim_end_matches(|c: char| !c.is_ascii_digit());
    let mark = &token[digits.len()..];
    let known = ["", ".", "°", "º", "ª", "st", "nd", "rd", "th", "er", "re"];
    if digits.is_empty() || !known.contains(&mark) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn month_of(token: &str, words: &DaysText) -> Option<i8> {
    let english = of(Lang::En)?;
    [words, english].into_iter().find_map(|w| {
        w.months
            .iter()
            .position(|names| names.iter().any(|n| i18n::is_lowercase_of(n, token)))
            .and_then(|i| i8::try_from(i + 1).ok())
    })
}

fn holiday(text: &str, words: &DaysText) -> Option<(Date, bool)> {
    let english = of(Lang::En)?;
    let (name, year) = match text.rsplit_once(' ') {
        Some((name, year)) if year.len() == 4 && number(year).is_some() => {
            (name.trim(), year.parse::<i16>().ok())
        }
        _ => (text, None),
    };
    let (_, month, day) = [words, english]
        .into_iter()
        .flat_map(|w| w.holidays)
        .find(|(n, _, _)| *n == name)?;
    Some((
        Date::new(year.unwrap_or(2000), *month, *day).ok()?,
        year.is_some(),
    ))
}

/// "16/12", "16.12.2027", "16-12-27", "2027-12-16" (day first, as in Europe).
fn numeric(text: &str) -> Option<(Date, bool)> {
    let text = text.trim_end_matches('.');
    let parts: Vec<&str> = text.split(['/', '.', '-']).collect();
    if !(2..=3).contains(&parts.len())
        || parts
            .iter()
            .any(|p| p.is_empty() || p.len() > 4 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let n: Vec<i16> = parts
        .iter()
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    let (year, month, day) = if parts[0].len() == 4 {
        (Some(n[0]), n[1], *n.get(2)?)
    } else {
        let year = n
            .get(2)
            .map(|&y| if parts[2].len() == 2 { 2000 + y } else { y });
        (year, n[1], n[0])
    };
    let date = Date::new(
        year.unwrap_or(2000),
        i8::try_from(month).ok()?,
        i8::try_from(day).ok()?,
    )
    .ok()?;
    Some((date, year.is_some()))
}

/// Puts a date written without a year in the year that makes it the next
/// one (until) or the last one (since). 29 February goes to a leap year.
fn roll(date: Date, today: Date, direction: Direction) -> Option<Date> {
    let step: i16 = match direction {
        Direction::Until => 1,
        Direction::Since => -1,
    };
    (0..=8).find_map(|i| {
        let candidate = Date::new(today.year() + step * i, date.month(), date.day()).ok()?;
        let fits = match direction {
            Direction::Until => candidate >= today,
            Direction::Since => candidate <= today,
        };
        fits.then_some(candidate)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> Date {
        Date::new(2026, 12, 15).unwrap()
    }

    fn days(query: &str) -> Option<i32> {
        answer_on(query, today()).map(|a| a.days)
    }

    #[test]
    fn english_until() {
        let _en = i18n::scoped(Lang::En);
        assert_eq!(days("days until 16 dec"), Some(1));
        assert_eq!(days("Days until Dec 16th"), Some(1));
        assert_eq!(days("how many days until christmas?"), Some(10));
        assert_eq!(days("days till the 1st of January"), Some(17));
        assert_eq!(days("days to 31/12"), Some(16));
        assert_eq!(days("days until 2027-12-15"), Some(365));
        let a = answer_on("days until 16 dec", today()).unwrap();
        assert_eq!(a.result(), "1 day");
        assert_eq!(a.question(), "Days until Wednesday, 16 December 2026");
    }

    #[test]
    fn past_dates_roll_to_next_year() {
        let _en = i18n::scoped(Lang::En);
        assert_eq!(days("days until 14 dec"), Some(364));
        assert_eq!(days("days until today 15 dec"), None);
        assert_eq!(days("days until 15 dec"), Some(0));
        assert_eq!(
            answer_on("days until 15 dec", today()).unwrap().result(),
            "Today"
        );
        // The next 29 February is in 2028.
        assert_eq!(days("days until 29 feb"), Some(441));
    }

    #[test]
    fn since() {
        let _en = i18n::scoped(Lang::En);
        assert_eq!(days("days since 1 jan"), Some(-348));
        assert_eq!(days("days since 20 dec"), Some(-360));
        let a = answer_on("days since 1 jan", today()).unwrap();
        assert_eq!(a.result(), "348 days");
        // A year given keeps the date, even in the future.
        let a = answer_on("days since 20 dec 2026", today()).unwrap();
        assert_eq!(a.result(), "in 5 days");
        let a = answer_on("days until 1 dec 2026", today()).unwrap();
        assert_eq!(a.result(), "14 days ago");
    }

    #[test]
    fn italian() {
        let _it = i18n::scoped(Lang::It);
        assert_eq!(days("giorni a 16 dic"), Some(1));
        assert_eq!(days("giorni al 25 dicembre"), Some(10));
        assert_eq!(days("giorni mancanti al 25 dicembre"), Some(10));
        assert_eq!(days("quanti giorni mancano a natale?"), Some(10));
        assert_eq!(days("giorni all'epifania"), Some(22));
        assert_eq!(days("giorni fino al 1° gennaio 2028"), Some(382));
        assert_eq!(days("giorni dal 1 gennaio"), Some(-348));
        assert_eq!(days("quanti giorni sono passati dal 15/11"), Some(-30));
        // English is understood too.
        assert_eq!(days("days until 16 dec"), Some(1));
        let a = answer_on("giorni a 16 dic", today()).unwrap();
        assert_eq!(a.result(), "1 giorno");
        assert_eq!(a.question(), "Giorni a mercoledì 16 dicembre 2026");
        let a = answer_on("giorni a 25 dic", today()).unwrap();
        assert_eq!(a.result(), "10 giorni");
        assert_eq!(a.value(), "10");
        let a = answer_on("giorni a 16 dic 2027", today()).unwrap();
        assert_eq!(a.result(), "366 giorni");
        assert_eq!(a.question(), "Giorni a giovedì 16 dicembre 2027");
    }

    #[test]
    fn other_languages() {
        let de = i18n::scoped(Lang::De);
        assert_eq!(days("tage bis weihnachten"), Some(10));
        assert_eq!(days("Tage bis zum 16. Dezember"), Some(1));
        drop(de);
        let fr = i18n::scoped(Lang::Fr);
        assert_eq!(days("jours jusqu'au 1er janvier"), Some(17));
        drop(fr);
        let _es = i18n::scoped(Lang::Es);
        assert_eq!(days("cuántos días faltan para el 16 de diciembre"), Some(1));
    }

    #[test]
    fn not_a_question_about_days() {
        let _it = i18n::scoped(Lang::It);
        assert_eq!(days("days"), None);
        assert_eq!(days("days until"), None);
        assert_eq!(days("giorni a roma"), None);
        assert_eq!(days("giorni a 32 dic"), None);
        assert_eq!(days("days until 16 dec 17 dec"), None);
        assert_eq!(days("days of thunder"), None);
        assert_eq!(days("giorni 16 dic"), None);
        assert_eq!(days("days until 30/02"), None);
    }
}
