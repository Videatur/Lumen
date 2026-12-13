//! Locale-aware number and date formatting.

use std::fmt::Write as _;

use super::{NumberFormat, current};

/// `x` with `decimals` decimals in the active number format
/// (`1.234,50` in Italian, `1,234.50` in English).
pub fn format_fixed(x: f64, decimals: usize) -> String {
    format_fixed_with(current().number, x, decimals)
}

fn format_fixed_with(format: NumberFormat, x: f64, decimals: usize) -> String {
    let text = format!("{:.decimals$}", x.abs());
    let (int, frac) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::with_capacity(text.len() + text.len() / 3 + 2);
    let is_zero = text.bytes().all(|b| b == b'0' || b == b'.');
    if x < 0.0 && !is_zero {
        out.push('-');
    }
    push_grouped(&mut out, int, format);
    if !frac.is_empty() {
        out.push(format.decimal);
        out.push_str(frac);
    }
    out
}

fn push_grouped(out: &mut String, digits: &str, format: NumberFormat) {
    let group = format
        .group
        .filter(|_| digits.len() >= 3 + usize::from(format.min_grouping.max(1)));
    for (i, c) in digits.chars().enumerate() {
        if let Some(sep) = group
            && i > 0
            && (digits.len() - i).is_multiple_of(3)
        {
            out.push(sep);
        }
        out.push(c);
    }
}

/// An integer with thousands separators (`579.012`).
pub fn format_integer(n: u64) -> String {
    let mut out = String::new();
    push_grouped(&mut out, &n.to_string(), current().number);
    out
}

/// Up to six significant digits, at most two decimals above 1
/// (`4,35`, `7.655,29`, `275.591`, `0,0254` in Italian).
pub fn format_number(x: f64) -> String {
    if x == 0.0 {
        return "0".to_owned();
    }
    #[allow(clippy::cast_possible_truncation, reason = "a small exponent")]
    let magnitude = x.abs().log10().floor() as i32;
    let decimals = if magnitude >= 0 {
        (5 - magnitude).clamp(0, 2)
    } else {
        (3 - magnitude).min(12)
    };
    let format = current().number;
    #[allow(clippy::cast_sign_loss, reason = "clamped above")]
    let text = format_fixed_with(format, x, decimals as usize);
    if text.contains(format.decimal) {
        text.trim_end_matches('0')
            .trim_end_matches(format.decimal)
            .to_owned()
    } else {
        text
    }
}

/// Rewrites a plain decimal number written with a dot (`2.5`, `-0.125`),
/// such as a calculator result, with the active decimal separator. Other
/// text is returned unchanged.
pub fn localize_decimal(text: &str) -> String {
    let decimal = current().number.decimal;
    let digits = text.strip_prefix('-').unwrap_or(text);
    let plain = digits.split_once('.').is_some_and(|(int, frac)| {
        !int.is_empty()
            && !frac.is_empty()
            && int.bytes().all(|b| b.is_ascii_digit())
            && frac.bytes().all(|b| b.is_ascii_digit())
    });
    if plain && decimal != '.' {
        text.replacen('.', &decimal.to_string(), 1)
    } else {
        text.to_owned()
    }
}

/// A date in the active short date pattern.
pub fn format_date(year: u16, month: u8, day: u8) -> String {
    render(current().date, year, month, day, 0, 0)
}

/// A time of day in the active short time pattern.
pub fn format_time(hour: u8, minute: u8) -> String {
    render(current().time, 2000, 1, 1, hour, minute)
}

/// A date and time in the active short date and time patterns.
pub fn format_datetime(year: u16, month: u8, day: u8, hour: u8, minute: u8) -> String {
    let locale = current();
    let mut out = render(locale.date, year, month, day, hour, minute);
    out.push(' ');
    out.push_str(&render(locale.time, year, month, day, hour, minute));
    out
}

/// Expands a Windows date/time pattern: `d dd M MM yy yyyy H HH h hh m mm
/// s ss tt` and `'quoted text'`; any other character is copied.
fn render(pattern: &str, year: u16, month: u8, day: u8, hour: u8, minute: u8) -> String {
    let mut out = String::with_capacity(pattern.len() + 4);
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let run = chars[i..].iter().take_while(|&&x| x == c).count();
        i += run;
        let pad = |out: &mut String, value: u32, width: usize| {
            // Writing to a String cannot fail.
            let _ = write!(out, "{value:0width$}");
        };
        match c {
            '\'' => {
                // A quoted literal; `''` is a single quote.
                if run >= 2 {
                    out.extend(std::iter::repeat_n('\'', run / 2));
                }
                if run % 2 == 1 {
                    while i < chars.len() && chars[i] != '\'' {
                        out.push(chars[i]);
                        i += 1;
                    }
                    i += 1;
                }
            }
            'd' => pad(&mut out, u32::from(day), run.min(2)),
            'M' => pad(&mut out, u32::from(month), run.min(2)),
            'y' if run <= 2 => pad(&mut out, u32::from(year % 100), 2),
            'y' => pad(&mut out, u32::from(year), 4),
            'H' => pad(&mut out, u32::from(hour), run.min(2)),
            'h' => pad(&mut out, u32::from((hour + 11) % 12 + 1), run.min(2)),
            'm' => pad(&mut out, u32::from(minute), run.min(2)),
            's' => pad(&mut out, 0, run.min(2)),
            't' => out.push_str(if hour < 12 { "AM" } else { "PM" }),
            other => out.extend(std::iter::repeat_n(other, run)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    #[test]
    fn italian_numbers() {
        let _it = scoped(Lang::It);
        assert_eq!(format_number(4.349_598), "4,35");
        assert_eq!(format_number(7655.293), "7.655,29");
        assert_eq!(format_number(275_590.55), "275.591");
        assert_eq!(format_number(0.0254), "0,0254");
        assert_eq!(format_number(-40.0), "-40");
        assert_eq!(format_fixed(1234.5, 2), "1.234,50");
        assert_eq!(format_fixed(-0.001, 2), "0,00");
        assert_eq!(format_integer(579_012), "579.012");
        assert_eq!(format_integer(0), "0");
        assert_eq!(format_integer(1_234_567), "1.234.567");
        assert_eq!(localize_decimal("2.5"), "2,5");
        assert_eq!(localize_decimal("0x1f.2"), "0x1f.2");
        assert_eq!(localize_decimal("3.5 kg"), "3.5 kg");
    }

    #[test]
    fn other_numbers() {
        let _en = scoped(Lang::En);
        assert_eq!(format_number(7655.293), "7,655.29");
        assert_eq!(localize_decimal("2.5"), "2.5");
        let _fr = scoped(Lang::Fr);
        assert_eq!(format_number(7655.293), "7\u{202f}655,29");
        let _es = scoped(Lang::Es);
        assert_eq!(format_number(7655.293), "7655,29");
        assert_eq!(format_integer(76_550), "76.550");
        let _de = scoped(Lang::De);
        assert_eq!(format_integer(1000), "1.000");
    }

    #[test]
    fn dates() {
        let _it = scoped(Lang::It);
        assert_eq!(format_datetime(2026, 5, 7, 9, 3), "07/05/2026 09:03");
        assert_eq!(format_date(2026, 12, 11), "11/12/2026");
        assert_eq!(
            render("d.M.yy 'h' h:mm tt", 2026, 5, 7, 15, 3),
            "7.5.26 h 3:03 PM"
        );
        assert_eq!(render("yyyy. MM. dd.", 2026, 5, 7, 0, 0), "2026. 05. 07.");
        let _hu = scoped(Lang::Hu);
        assert_eq!(format_date(2026, 5, 7), "2026. 05. 07.");
    }
}
