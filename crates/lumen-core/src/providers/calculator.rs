//! Inline answers to arithmetic, unit and currency conversions.

use std::time::{Duration, Instant};

use super::Provider;
use crate::convert::{CONVERSION_ID, Converter};
use crate::matcher::Query;
use crate::{Action, ItemKind, SearchItem, i18n};

/// Always shown first when present.
const CALCULATOR_SCORE: u32 = 10_000;
/// Evaluation is interrupted after this long, so `9^9^9^9` cannot freeze the UI.
const TIME_BUDGET: Duration = Duration::from_millis(40);

/// Unit and currency conversion through [`Converter`] (`7km`, `7 usd`),
/// then maths and base conversion through [`fend_core`]
/// (`2+2`, `sqrt(2)`, `0xff to decimal`, `20% of 80`).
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

/// Evaluates `text`, returning the formatted result if it is a meaningful
/// calculation (not a bare echo of a number).
pub fn evaluate(text: &str) -> Option<String> {
    if !looks_like_math(text) {
        return None;
    }
    let expr = normalize(text);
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
    fn runaway_expression_is_interrupted() {
        let start = Instant::now();
        let _ = evaluate("9^9^9^9");
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
