//! Platform-independent description of a global hotkey, parsed from the
//! configuration (e.g. `"alt+space"`, `"ctrl+shift+k"`).

use std::fmt;
use std::str::FromStr;

use crate::Error;

/// The non-modifier key of a [`Hotkey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Space,
    /// An ASCII letter (stored upper-case) or digit.
    Char(char),
    /// `F1`..=`F24`.
    Function(u8),
}

/// A global shortcut such as `alt+space`: modifiers plus one key.
#[allow(clippy::struct_excessive_bools, reason = "one flag per modifier key")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Windows key.
    pub win: bool,
    pub key: Key,
}

impl FromStr for Hotkey {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let invalid = || Error::InvalidHotkey(s.to_owned());
        let mut hotkey = Self {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            key: Key::Space,
        };
        let mut key = None;
        for part in s.split(['+', '-']).map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => hotkey.ctrl = true,
                "alt" => hotkey.alt = true,
                "shift" => hotkey.shift = true,
                "win" | "super" | "meta" => hotkey.win = true,
                "space" => key = Some(Key::Space),
                p if p.len() == 1 => {
                    let c = p.chars().next().ok_or_else(invalid)?;
                    if !c.is_ascii_alphanumeric() {
                        return Err(invalid());
                    }
                    key = Some(Key::Char(c.to_ascii_uppercase()));
                }
                p if p.starts_with('f') => {
                    let n: u8 = p[1..].parse().map_err(|_| invalid())?;
                    if !(1..=24).contains(&n) {
                        return Err(invalid());
                    }
                    key = Some(Key::Function(n));
                }
                _ => return Err(invalid()),
            }
        }
        hotkey.key = key.ok_or_else(invalid)?;
        if !(hotkey.ctrl || hotkey.alt || hotkey.win || matches!(hotkey.key, Key::Function(_))) {
            // A bare letter or Shift+letter would swallow normal typing.
            return Err(invalid());
        }
        Ok(hotkey)
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
            (self.win, "Win+"),
        ] {
            if on {
                f.write_str(name)?;
            }
        }
        match self.key {
            Key::Space => f.write_str("Spazio"),
            Key::Char(c) => write!(f, "{c}"),
            Key::Function(n) => write!(f, "F{n}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default() {
        let h: Hotkey = "alt+space".parse().unwrap();
        assert!(h.alt && !h.ctrl);
        assert_eq!(h.key, Key::Space);
        assert_eq!(h.to_string(), "Alt+Spazio");
    }

    #[test]
    fn parses_combo() {
        let h: Hotkey = "Ctrl+Shift+K".parse().unwrap();
        assert!(h.ctrl && h.shift);
        assert_eq!(h.key, Key::Char('K'));
        let f: Hotkey = "f13".parse().unwrap();
        assert_eq!(f.key, Key::Function(13));
    }

    #[test]
    fn rejects_bad() {
        for bad in ["", "alt", "k", "shift+k", "alt+f25", "alt+?", "hyper+k"] {
            assert!(bad.parse::<Hotkey>().is_err(), "{bad}");
        }
    }
}
