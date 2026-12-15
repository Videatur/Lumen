//! Inline answers to arithmetic, unit and currency conversions.

use std::time::{Duration, Instant};

use super::Provider;
use crate::color::{COLOR_ID, Color};
use crate::convert::{CONVERSION_ID, Converter};
use crate::days::{self, DAYS_ID};
use crate::matcher::Query;
use crate::{Action, ItemKind, SearchItem, i18n};

/// Always shown first when present.
const CALCULATOR_SCORE: u32 = 10_000;
/// Evaluation is interrupted after this long, so `9^9^9^9` cannot freeze the UI.
const TIME_BUDGET: Duration = Duration::from_millis(40);

/// Unit and currency conversion through [`Converter`] (`7km`, `7 usd`),
/// then maths and base conversion through [`fend_core`]
/// (`2+2`, `sqrt(2)`, `0xff to decimal`); `N%` means N/100 (`20% di 80`).
#[derive(Debug, Default, Clone)]
pub struct CalculatorProvider {
    converter: Option<Converter>,
    /// Arithmetic is on (the "calculator" result category).
    math: bool,
}

impl CalculatorProvider {
    /// Conversions when `converter` is given, arithmetic when `math`.
    pub fn new(converter: Option<Converter>, math: bool) -> Self {
        Self { converter, math }
    }
}

struct Deadline(Instant);

impl fend_core::Interrupt for Deadline {
    fn should_interrupt(&self) -> bool {
        Instant::now() >= self.0
    }
}

/// Avoids sending plain words (app names) to the evaluator: fend would
/// happily turn `pi` or `day` into a number.
fn looks_like_math(text: &str) -> bool {
    text.starts_with('=') || text.chars().any(|c| c.is_ascii_digit())
}

/// Accepts the decimal comma (`3,5 * 2`) when no dot is present
/// and every comma sits between two digits.
fn normalize(text: &str) -> String {
    let text = text.strip_prefix('=').unwrap_or(text).trim();
    if text.contains('.') || !text.contains(',') {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let all_decimal = bytes.iter().enumerate().all(|(i, &b)| {
        b != b','
            || (i > 0
                && bytes[i - 1].is_ascii_digit()
                && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
    });
    if all_decimal {
        text.replace(',', ".")
    } else {
        text.to_owned()
    }
}

/// Whether `word` applies a percentage to what follows ("of", "di", "von").
fn is_percent_of(word: &str) -> bool {
    let word = word.to_lowercase();
    i18n::keyword_languages().any(|m| m.percent_of.contains(&word.as_str()))
}

/// Turns every percentage `N%` into the number `N/100`, so `20% * 100`
/// is 20 (fend would answer 2000%) and `20% di 80` is 16 in any language.
/// A `%` followed by a number stays the remainder operator (`10 % 3`).
fn rewrite_percent(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '%' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let rewritten = percent_operand(&out).and_then(|start| {
            let mut next = i + 1;
            while chars.get(next).is_some_and(|c| c.is_whitespace()) {
                next += 1;
            }
            match chars.get(next) {
                None => Some((start, next, false)),
                Some(c) if "+-*/^)×÷−".contains(*c) => Some((start, next, false)),
                Some(c) if c.is_alphabetic() => {
                    let end = (next..chars.len())
                        .find(|&j| !(chars[j].is_alphabetic() || "'’".contains(chars[j])))
                        .unwrap_or(chars.len());
                    let word: String = chars[next..end].iter().collect();
                    is_percent_of(&word).then_some((start, end, true))
                }
                _ => None,
            }
        });
        if let Some((start, resume, of)) = rewritten {
            let number = out.split_off(start);
            out.push('(');
            out.push_str(number.trim_end());
            out.push_str("/100)");
            if of {
                out.push_str(" *");
            } else if resume > i + 1 {
                out.push(' ');
            }
            i = resume;
        } else {
            out.push('%');
            i += 1;
        }
    }
    out
}

/// Byte offset in `before` where the number just before a `%` starts.
fn percent_operand(before: &str) -> Option<usize> {
    let trimmed = before.trim_end();
    let start = trimmed
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_digit() || *c == '.')
        .last()?
        .0;
    trimmed[start..]
        .chars()
        .any(|c| c.is_ascii_digit())
        .then_some(start)
}

/// Evaluates `text`, returning the formatted result if it is a meaningful
/// calculation (not a bare echo of a number).
pub fn evaluate(text: &str) -> Option<String> {
    if !looks_like_math(text) {
        return None;
    }
    let expr = rewrite_percent(&normalize(text));
    if expr.is_empty() {
        return None;
    }
    let mut context = fend_core::Context::new();
    let deadline = Deadline(Instant::now() + TIME_BUDGET);
    let result = fend_core::evaluate_with_interrupt(&expr, &mut context, &deadline).ok()?;
    let main = result.get_main_result().trim();
    // fend marks inexact results ("approx. 1.41"); Spotlight shows the bare number.
    let main = main.strip_prefix("approx.").map_or(main, str::trim_start);
    if main.is_empty() || result.output_is_empty() || main == expr {
        return None;
    }
    Some(i18n::localize_decimal(main))
}

impl Provider for CalculatorProvider {
    fn name(&self) -> &'static str {
        "calculator"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        // A colour, like Raycast: `#EE5B27`, `rgb(238 91 39)`, `hsl(…)`.
        if self.math
            && let Some(color) = Color::parse(query.text)
        {
            out.push(SearchItem {
                id: COLOR_ID.to_owned(),
                title: color.hex(),
                subtitle: color.rgb(),
                kind: ItemKind::Calculator,
                action: Action::CopyToClipboard(color.hex()),
                secondary_action: Some(Action::CopyToClipboard(color.rgb())),
                score: CALCULATOR_SCORE,
            });
            return;
        }
        // "days until 16 dec" = 1 day, "giorni a natale".
        if self.math
            && let Some(answer) = days::answer(query.text)
        {
            out.push(SearchItem {
                id: DAYS_ID.to_owned(),
                title: answer.result(),
                subtitle: format!("{} =", answer.question()),
                kind: ItemKind::Calculator,
                action: Action::CopyToClipboard(answer.result()),
                secondary_action: Some(Action::CopyToClipboard(answer.value())),
                score: CALCULATOR_SCORE,
            });
            return;
        }
        if let Some(conversion) = self.converter.as_ref().and_then(|c| c.convert(query.text)) {
            out.push(SearchItem {
                id: CONVERSION_ID.to_owned(),
                title: conversion.result.clone(),
                subtitle: format!("{} =", conversion.from),
                kind: ItemKind::Calculator,
                action: Action::CopyToClipboard(conversion.result),
                secondary_action: Some(Action::CopyToClipboard(conversion.value)),
                score: CALCULATOR_SCORE,
            });
            return;
        }
        if !self.math {
            return;
        }
        let Some(result) = evaluate(query.text) else {
            return;
        };
        out.push(SearchItem {
            id: "calculator".to_owned(),
            title: result.clone(),
            subtitle: format!("{} =", query.text.trim_start_matches('=').trim()),
            kind: ItemKind::Calculator,
            action: Action::CopyToClipboard(result),
            secondary_action: None,
            score: CALCULATOR_SCORE,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic() {
        assert_eq!(evaluate("2+2").as_deref(), Some("4"));
        assert_eq!(evaluate("(3 + 4) * 2").as_deref(), Some("14"));
        assert_eq!(evaluate("= 10/4").as_deref(), Some("2.5"));
    }

    #[test]
    fn inexact_results_have_no_approx_prefix() {
        let r = evaluate("(5+7)*5+sqrt(8)").unwrap();
        assert!(r.starts_with("62.828"), "{r}");
    }

    #[test]
    fn italian_decimal_comma() {
        assert_eq!(evaluate("3,5*2").as_deref(), Some("7"));
        // A comma followed by a space is an argument separator, not a decimal.
        assert_eq!(normalize("max(1, 2)"), "max(1, 2)");
    }

    #[test]
    fn results_use_the_locale_decimal_separator() {
        let _it = i18n::scoped(i18n::Lang::It);
        assert_eq!(evaluate("10/4").as_deref(), Some("2,5"));
        assert_eq!(evaluate("3,5*3").as_deref(), Some("10,5"));
    }

    #[test]
    fn units() {
        let r = evaluate("1 km to m").unwrap();
        assert!(r.starts_with("1000"), "{r}");
    }

    #[test]
    fn ignores_words_and_echoes() {
        assert_eq!(evaluate("notepad"), None);
        assert_eq!(evaluate("42"), None);
        assert_eq!(evaluate("chrome 2"), None);
    }

    #[test]
    fn percent_is_a_hundredth() {
        assert_eq!(evaluate("20% * 100").as_deref(), Some("20"));
        assert_eq!(evaluate("20%*100").as_deref(), Some("20"));
        assert_eq!(evaluate("100 * 20%").as_deref(), Some("20"));
        assert_eq!(evaluate("50%").as_deref(), Some("0.5"));
        assert_eq!(evaluate("12.5% * 8").as_deref(), Some("1"));
        assert_eq!(evaluate("100 + 20%").as_deref(), Some("100.2"));
    }

    #[test]
    fn percent_sign_before_a_number_is_the_remainder() {
        assert_eq!(evaluate("10 % 3").as_deref(), Some("1"));
        assert_eq!(evaluate("10%3").as_deref(), Some("1"));
    }

    #[test]
    fn percent_of_in_english_always() {
        let _it = i18n::scoped(i18n::Lang::It);
        assert_eq!(evaluate("20% of 80").as_deref(), Some("16"));
        assert_eq!(evaluate("20 % of 80").as_deref(), Some("16"));
    }

    #[test]
    fn percent_of_in_every_language() {
        let cases = [
            (i18n::Lang::It, "20 % di 80"),
            (i18n::Lang::It, "20% DEL 80"),
            (i18n::Lang::De, "20 % von 80"),
            (i18n::Lang::Fr, "20 % de 80"),
            (i18n::Lang::Es, "20% de 80"),
            (i18n::Lang::Pt, "20% de 80"),
            (i18n::Lang::Nl, "20% van 80"),
            (i18n::Lang::Sv, "20 % av 80"),
            (i18n::Lang::Da, "20 % af 80"),
            (i18n::Lang::Fi, "20 % luvusta 80"),
            (i18n::Lang::Et, "20% arvust 80"),
            (i18n::Lang::Pl, "20% z 80"),
            (i18n::Lang::Cs, "20 % z 80"),
            (i18n::Lang::Sk, "20 % z 80"),
            (i18n::Lang::Sl, "20 % od 80"),
            (i18n::Lang::Hr, "20 % od 80"),
            (i18n::Lang::Bg, "20% от 80"),
            (i18n::Lang::El, "20% του 80"),
            (i18n::Lang::Lt, "20 % iš 80"),
            (i18n::Lang::Lv, "20% no 80"),
            (i18n::Lang::Ro, "20% din 80"),
            (i18n::Lang::Ga, "20% de 80"),
            (i18n::Lang::Mt, "20% ta' 80"),
        ];
        for (lang, query) in cases {
            let _guard = i18n::scoped(lang);
            assert_eq!(evaluate(query).as_deref(), Some("16"), "{lang:?} {query:?}");
        }
        let _it = i18n::scoped(i18n::Lang::It);
        assert_eq!(evaluate("2,5% di 640").as_deref(), Some("16"));
    }

    #[test]
    fn percent_rewrite_shape() {
        assert_eq!(rewrite_percent("20% * 100"), "(20/100) * 100");
        assert_eq!(rewrite_percent("20 % of 100"), "(20/100) * 100");
        assert_eq!(rewrite_percent("10 % 3"), "10 % 3");
        assert_eq!(rewrite_percent("x% * 2"), "x% * 2");
    }

    #[test]
    fn colours_are_answered() {
        let provider = CalculatorProvider::new(None, true);
        let mut out = Vec::new();
        provider.search(&Query::parse("#ee5b27").unwrap(), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, COLOR_ID);
        assert_eq!(out[0].title, "#EE5B27");
        assert_eq!(out[0].subtitle, "rgb(238, 91, 39)");
        out.clear();
        CalculatorProvider::new(None, false).search(&Query::parse("#ee5b27").unwrap(), &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn runaway_expression_is_interrupted() {
        let start = Instant::now();
        let _ = evaluate("9^9^9^9");
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
