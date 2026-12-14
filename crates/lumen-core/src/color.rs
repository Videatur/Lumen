//! Colours typed in the search bar, like Raycast's: `#EE5B27`,
//! `rgb(238 91 39)`, `hsl(16, 85%, 54%)`. The calculator turns one into
//! a result whose panel shows the colour and its other notations.
//!
//! Only explicit notations are read: a bare word ("red") or six hex digits
//! without `#` would steal searches for applications and files.

/// The id of the colour result.
pub const COLOR_ID: &str = "color";

/// A colour in sRGB, with its opacity between 0 and 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub alpha: f64,
}

/// The notations shown in the panel, in order.
pub const FORMATS: [&str; 5] = ["HEX", "RGB", "HSL", "HSB", "OKLCH"];

impl Color {
    /// `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`, `rgb()`/`rgba()` and
    /// `hsl()`/`hsla()` in the comma or the space syntax of CSS.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        if let Some(hex) = text.strip_prefix('#') {
            return parse_hex(hex);
        }
        let (name, rest) = text.split_once('(')?;
        let inner = rest.strip_suffix(')')?;
        let (values, alpha) = arguments(inner)?;
        let alpha = alpha.map_or(Some(1.), parse_alpha)?;
        match name.trim() {
            "rgb" | "rgba" => {
                let [r, g, b] = values;
                Some(Self {
                    r: parse_channel(r)?,
                    g: parse_channel(g)?,
                    b: parse_channel(b)?,
                    alpha,
                })
            }
            "hsl" | "hsla" => {
                let [hue, saturation, lightness] = values;
                let [r, g, b] = hsl_to_rgb(
                    parse_hue(hue)?,
                    parse_fraction(saturation)?,
                    parse_fraction(lightness)?,
                );
                Some(Self { r, g, b, alpha })
            }
            _ => None,
        }
    }

    /// Whether it is see-through at all.
    fn translucent(&self) -> bool {
        self.alpha < 1.
    }

    /// `#EE5B27`, or `#EE5B2780` when translucent.
    pub fn hex(&self) -> String {
        let hex = format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b);
        if self.translucent() {
            format!("{hex}{:02X}", to_byte(self.alpha))
        } else {
            hex
        }
    }

    /// `rgb(238, 91, 39)`, or `rgba(238, 91, 39, 0.5)`.
    pub fn rgb(&self) -> String {
        let (r, g, b) = (self.r, self.g, self.b);
        if self.translucent() {
            format!("rgba({r}, {g}, {b}, {})", decimal(self.alpha, 2))
        } else {
            format!("rgb({r}, {g}, {b})")
        }
    }

    /// `hsl(16, 85%, 54%)`, or `hsla(…, 0.5)`.
    pub fn hsl(&self) -> String {
        let (h, s, l) = self.hsl_parts();
        if self.translucent() {
            format!("hsla({h}, {s}%, {l}%, {})", decimal(self.alpha, 2))
        } else {
            format!("hsl({h}, {s}%, {l}%)")
        }
    }

    /// Hue, saturation and brightness: `hsb(16, 84%, 93%)`.
    pub fn hsb(&self) -> String {
        let [r, g, b] = self.unit();
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let saturation = if max < f64::EPSILON {
            0.
        } else {
            (max - min) / max
        };
        format!(
            "hsb({}, {}%, {}%)",
            round(hue(r, g, b)) % 360,
            round(saturation * 100.),
            round(max * 100.)
        )
    }

    /// `oklch(64.2% 0.188 40.1)`, the perceptual notation of modern CSS.
    pub fn oklch(&self) -> String {
        let [l, c, h] = self.oklch_parts();
        let alpha = if self.translucent() {
            format!(" / {}", decimal(self.alpha, 2))
        } else {
            String::new()
        };
        format!(
            "oklch({}% {} {}{alpha})",
            decimal(l * 100., 1),
            decimal(c, 3),
            decimal(h, 1)
        )
    }

    /// Each notation with its name, as in [`FORMATS`].
    pub fn formats(&self) -> [(&'static str, String); 5] {
        [
            (FORMATS[0], self.hex()),
            (FORMATS[1], self.rgb()),
            (FORMATS[2], self.hsl()),
            (FORMATS[3], self.hsb()),
            (FORMATS[4], self.oklch()),
        ]
    }

    /// `0xRRGGBBAA`, as GPUI's `rgba()` takes it.
    pub fn rgba_u32(&self) -> u32 {
        u32::from_be_bytes([self.r, self.g, self.b, to_byte(self.alpha)])
    }

    /// Whether dark text reads better than light text on it; a mostly
    /// see-through colour counts as dark, as the window behind it is.
    pub fn is_light(&self) -> bool {
        self.oklch_parts()[0] > 0.7 && self.alpha >= 0.5
    }

    fn unit(&self) -> [f64; 3] {
        [self.r, self.g, self.b].map(|c| f64::from(c) / 255.)
    }

    fn hsl_parts(&self) -> (u32, u32, u32) {
        let [r, g, b] = self.unit();
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let lightness = f64::midpoint(max, min);
        let delta = max - min;
        let saturation = if delta < f64::EPSILON {
            0.
        } else {
            delta / (1. - (2. * lightness - 1.).abs())
        };
        (
            round(hue(r, g, b)) % 360,
            round(saturation * 100.),
            round(lightness * 100.),
        )
    }

    /// Lightness (0–1), chroma and hue in degrees, through Oklab.
    fn oklch_parts(&self) -> [f64; 3] {
        let [red, green, blue] = self.unit().map(|c| {
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        let long =
            (0.412_221_470_8 * red + 0.536_332_536_3 * green + 0.051_445_992_9 * blue).cbrt();
        let medium =
            (0.211_903_498_2 * red + 0.680_699_545_1 * green + 0.107_396_956_6 * blue).cbrt();
        let short =
            (0.088_302_461_9 * red + 0.281_718_837_6 * green + 0.629_978_700_5 * blue).cbrt();
        let lightness = 0.210_454_255_3 * long + 0.793_617_785 * medium - 0.004_072_046_8 * short;
        let green_red = 1.977_998_495_1 * long - 2.428_592_205 * medium + 0.450_593_709_9 * short;
        let blue_yellow = 0.025_904_037_1 * long + 0.782_771_766_2 * medium - 0.808_675_766 * short;
        let chroma = green_red.hypot(blue_yellow);
        let hue = if chroma < 0.000_5 {
            0.
        } else {
            blue_yellow.atan2(green_red).to_degrees().rem_euclid(360.)
        };
        [lightness, chroma, hue]
    }
}

fn parse_hex(hex: &str) -> Option<Color> {
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |i: usize| u8::from_str_radix(&hex[i..=i], 16).ok();
    let pair = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let (red, green, blue, opacity) = match hex.len() {
        3 | 4 => (
            digit(0)? * 17,
            digit(1)? * 17,
            digit(2)? * 17,
            if hex.len() == 4 { digit(3)? * 17 } else { 255 },
        ),
        6 | 8 => (
            pair(0)?,
            pair(2)?,
            pair(4)?,
            if hex.len() == 8 { pair(6)? } else { 255 },
        ),
        _ => return None,
    };
    Some(Color {
        r: red,
        g: green,
        b: blue,
        alpha: f64::from(opacity) / 255.,
    })
}

/// The three values and the opacity, from `238, 91, 39, 0.5` or
/// `238 91 39 / 50%`.
fn arguments(inner: &str) -> Option<([&str; 3], Option<&str>)> {
    let (main, slash) = match inner.split_once('/') {
        Some((main, alpha)) => (main, Some(alpha.trim())),
        None => (inner, None),
    };
    let parts: Vec<&str> = if main.contains(',') {
        main.split(',').map(str::trim).collect()
    } else {
        main.split_whitespace().collect()
    };
    match (parts.as_slice(), slash) {
        ([a, b, c], alpha) => Some(([a, b, c], alpha)),
        ([a, b, c, alpha], None) if main.contains(',') => Some(([a, b, c], Some(alpha))),
        _ => None,
    }
}

fn number(text: &str) -> Option<f64> {
    let value: f64 = text.trim().parse().ok()?;
    value.is_finite().then_some(value)
}

/// 0–255, or a percentage of it.
fn parse_channel(text: &str) -> Option<u8> {
    let value = match text.strip_suffix('%') {
        Some(percent) => number(percent)? / 100. * 255.,
        None => number(text)?,
    };
    (0. ..=255.).contains(&value).then(|| to_byte(value / 255.))
}

/// 0–1, or a percentage.
fn parse_alpha(text: &str) -> Option<f64> {
    let value = match text.strip_suffix('%') {
        Some(percent) => number(percent)? / 100.,
        None => number(text)?,
    };
    (0. ..=1.).contains(&value).then_some(value)
}

/// A percentage, with or without its sign, as 0–1.
fn parse_fraction(text: &str) -> Option<f64> {
    let value = number(text.strip_suffix('%').unwrap_or(text))? / 100.;
    (0. ..=1.).contains(&value).then_some(value)
}

/// Degrees, with or without `deg`.
fn parse_hue(text: &str) -> Option<f64> {
    Some(number(text.strip_suffix("deg").unwrap_or(text))?.rem_euclid(360.))
}

fn hsl_to_rgb(hue: f64, saturation: f64, lightness: f64) -> [u8; 3] {
    let chroma = (1. - (2. * lightness - 1.).abs()) * saturation;
    let sector = hue / 60.;
    let second = chroma * (1. - (sector.rem_euclid(2.) - 1.).abs());
    let channels = match sector {
        s if s < 1. => [chroma, second, 0.],
        s if s < 2. => [second, chroma, 0.],
        s if s < 3. => [0., chroma, second],
        s if s < 4. => [0., second, chroma],
        s if s < 5. => [second, 0., chroma],
        _ => [chroma, 0., second],
    };
    let lift = lightness - chroma / 2.;
    channels.map(|c| to_byte(c + lift))
}

/// Hue in degrees of a colour whose channels are 0–1.
fn hue(r: f64, g: f64, b: f64) -> f64 {
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    if delta < f64::EPSILON {
        return 0.;
    }
    let sector = if (max - r).abs() < f64::EPSILON {
        ((g - b) / delta).rem_euclid(6.)
    } else if (max - g).abs() < f64::EPSILON {
        (b - r) / delta + 2.
    } else {
        (r - g) / delta + 4.
    };
    sector * 60.
}

/// 0–1 to 0–255, rounded.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0–255 first"
)]
fn to_byte(unit: f64) -> u8 {
    (unit * 255.).round().clamp(0., 255.) as u8
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "only for hues and percentages, 0–360"
)]
fn round(value: f64) -> u32 {
    value.round().max(0.) as u32
}

/// At most `places` decimals, without trailing zeros: 0.5, 64.2, 1.
fn decimal(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORANGE: Color = Color {
        r: 0xEE,
        g: 0x5B,
        b: 0x27,
        alpha: 1.,
    };

    #[test]
    fn hex_notations() {
        assert_eq!(Color::parse("#EE5B27"), Some(ORANGE));
        assert_eq!(Color::parse("  #ee5b27 "), Some(ORANGE));
        assert_eq!(
            Color::parse("#fff").map(|c| c.hex()).as_deref(),
            Some("#FFFFFF")
        );
        assert_eq!(
            Color::parse("#EE5B2780").map(|c| c.hex()).as_deref(),
            Some("#EE5B2780")
        );
        assert_eq!(
            Color::parse("#f008").map(|c| c.hex()).as_deref(),
            Some("#FF000088")
        );
    }

    #[test]
    fn functional_notations() {
        assert_eq!(Color::parse("rgb(238, 91, 39)"), Some(ORANGE));
        assert_eq!(Color::parse("RGB(238 91 39)"), Some(ORANGE));
        assert_eq!(
            Color::parse("hsl(16, 85%, 54%)")
                .map(|c| c.hex())
                .as_deref(),
            Some("#ED5B26")
        );
        assert_eq!(
            Color::parse("hsl(120deg 100% 25%)")
                .map(|c| c.hex())
                .as_deref(),
            Some("#008000")
        );
        let half = Color::parse("rgba(238, 91, 39, 0.5)").unwrap();
        assert!((half.alpha - 0.5).abs() < 1e-9);
        assert_eq!(Color::parse("rgb(238 91 39 / 50%)"), Some(half));
        assert_eq!(
            Color::parse("rgb(100%, 0%, 0%)")
                .map(|c| c.hex())
                .as_deref(),
            Some("#FF0000")
        );
    }

    #[test]
    fn not_colours() {
        for text in [
            "EE5B27",
            "#EE5B2",
            "#GGGGGG",
            "#",
            "red",
            "rgb(300, 0, 0)",
            "rgb(1, 2)",
            "rgb(1 2 3",
            "hsl(10, 200%, 50%)",
            "notepad",
            "rgb(1, 2, 3, 4, 5)",
        ] {
            assert_eq!(Color::parse(text), None, "{text}");
        }
    }

    #[test]
    fn all_notations_of_an_orange() {
        assert_eq!(
            ORANGE.formats().map(|(_, value)| value),
            [
                "#EE5B27".to_owned(),
                "rgb(238, 91, 39)".to_owned(),
                "hsl(16, 85%, 54%)".to_owned(),
                "hsb(16, 84%, 93%)".to_owned(),
                "oklch(65.7% 0.192 38.3)".to_owned(),
            ]
        );
    }

    #[test]
    fn translucent_notations() {
        let c = Color::parse("#EE5B2780").unwrap();
        assert_eq!(c.rgb(), "rgba(238, 91, 39, 0.5)");
        assert!(c.oklch().ends_with(" / 0.5)"), "{}", c.oklch());
        assert_eq!(c.rgba_u32(), 0xEE5B_2780);
    }

    #[test]
    fn greys_have_no_hue() {
        let grey = Color::parse("#808080").unwrap();
        assert_eq!(grey.hsl(), "hsl(0, 0%, 50%)");
        assert!(grey.oklch().ends_with(" 0 0)"), "{}", grey.oklch());
        assert!(Color::parse("#ffffff").unwrap().is_light());
        assert!(!Color::parse("#000000").unwrap().is_light());
    }
}
