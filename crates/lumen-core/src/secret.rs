//! API keys and other secrets of `config.toml`, stored encrypted.
//!
//! A [`Secret`] is written to the file as `"dpapi:<base64>"`: the value
//! encrypted for the signed-in Windows user by the [`DataProtector`] set
//! with [`set_protector`] at startup, so another account (or a copy of the
//! file on another PC) cannot read it. A plain value typed into the file by
//! hand is still accepted, and [`crate::Config::load_or_create`] rewrites
//! it encrypted. The value is never shown by `Debug`, so a configuration
//! can be logged without its keys.

use std::fmt;
use std::sync::OnceLock;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::platform::DataProtector;

/// Marks an encrypted value in `config.toml`.
const PREFIX: &str = "dpapi:";

static PROTECTOR: OnceLock<Box<dyn DataProtector>> = OnceLock::new();

/// Sets the protector that encrypts the secrets of the configuration, once,
/// before the configuration is loaded. Without one (off Windows) secrets
/// are kept as they are.
pub fn set_protector(protector: Box<dyn DataProtector>) {
    if PROTECTOR.set(protector).is_err() {
        log::warn!("the secrets' protector is already set");
    }
}

#[cfg(not(test))]
fn with_protector<R>(f: impl FnOnce(Option<&dyn DataProtector>) -> R) -> R {
    f(PROTECTOR.get().map(Box::as_ref))
}

#[cfg(test)]
thread_local! {
    static TEST_PROTECTOR: std::cell::RefCell<Option<Box<dyn DataProtector>>> =
        const { std::cell::RefCell::new(None) };
}

/// In tests, each thread has its own protector (see [`scoped_protector`]).
#[cfg(test)]
fn with_protector<R>(f: impl FnOnce(Option<&dyn DataProtector>) -> R) -> R {
    TEST_PROTECTOR.with_borrow(|p| f(p.as_deref()))
}

/// Uses `protector` on this test thread.
#[cfg(test)]
pub(crate) fn scoped_protector(protector: Option<Box<dyn DataProtector>>) {
    TEST_PROTECTOR.set(protector);
}

/// A key or password of the configuration: encrypted on disk, hidden from
/// `Debug`. Two secrets are equal when their values are.
#[derive(Clone, Default)]
pub struct Secret {
    value: String,
    /// The encrypted form read from the file, written back as it was while
    /// the value does not change (DPAPI gives a new one each time), and
    /// kept even when it cannot be decrypted.
    sealed: Option<String>,
}

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            sealed: None,
        }
    }

    /// The value, to send to the service it is the key of.
    pub fn expose(&self) -> &str {
        &self.value
    }

    /// No value (or only spaces).
    pub fn is_blank(&self) -> bool {
        self.value.trim().is_empty()
    }

    /// The value is in the file as typed, and could be encrypted.
    pub fn needs_sealing(&self) -> bool {
        !self.is_blank() && self.sealed.is_none() && with_protector(|p| p.is_some())
    }
}

impl From<&str> for Secret {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for Secret {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl PartialEq for Secret {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl Eq for Secret {}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.value.is_empty() {
            f.write_str("Secret(\"\")")
        } else {
            f.write_str("Secret(<redacted>)")
        }
    }
}

impl Serialize for Secret {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Some(sealed) = &self.sealed {
            return serializer.serialize_str(sealed);
        }
        if self.value.is_empty() {
            return serializer.serialize_str("");
        }
        let sealed = with_protector(|protector| {
            let protector = protector?;
            match protector.protect(self.value.as_bytes()) {
                Ok(bytes) => Some(format!("{PREFIX}{}", base64::encode(&bytes))),
                Err(err) => {
                    // Rather a key in clear than a key lost.
                    log::warn!("cannot encrypt a key of the configuration: {err}");
                    None
                }
            }
        });
        serializer.serialize_str(sealed.as_deref().unwrap_or(&self.value))
    }
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let Some(encoded) = text.strip_prefix(PREFIX) else {
            return Ok(Self::new(text));
        };
        let value = with_protector(|protector| {
            let protector = protector.ok_or("no protector on this system")?;
            let bytes = base64::decode(encoded.trim()).ok_or("not base64")?;
            let plain = protector.unprotect(&bytes).map_err(|e| e.to_string())?;
            String::from_utf8(plain).map_err(|_| "not UTF-8".to_owned())
        });
        let value = value.unwrap_or_else(|err: String| {
            log::warn!(
                "cannot decrypt a key of the configuration ({err}); it was encrypted by \
                 another Windows user or PC: type it again"
            );
            String::new()
        });
        Ok(Self {
            value,
            sealed: Some(text),
        })
    }
}

/// Standard base64 with padding (RFC 4648), for the encrypted bytes.
mod base64 {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(bytes: &[u8]) -> String {
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                chunk.get(1).copied().unwrap_or(0),
                chunk.get(2).copied().unwrap_or(0),
            ];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize]));
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    pub fn decode(text: &str) -> Option<Vec<u8>> {
        let text = text.as_bytes();
        if !text.len().is_multiple_of(4) {
            return None;
        }
        let mut out = Vec::with_capacity(text.len() / 4 * 3);
        for (index, chunk) in text.chunks(4).enumerate() {
            let last = index + 1 == text.len() / 4;
            let padding = chunk.iter().rev().take_while(|&&c| c == b'=').count();
            if padding > 2 || (padding > 0 && !last) {
                return None;
            }
            let mut n = 0u32;
            for &c in &chunk[..4 - padding] {
                let digit = ALPHABET.iter().position(|&a| a == c)?;
                n = (n << 6) | u32::try_from(digit).ok()?;
            }
            n <<= 6 * padding;
            let bytes = n.to_be_bytes();
            out.extend_from_slice(&bytes[1..4 - padding]);
        }
        Some(out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Reverses the bytes and adds a marker, so tampering is noticed.
    pub(crate) struct Reverse;

    impl DataProtector for Reverse {
        fn protect(&self, data: &[u8]) -> crate::Result<Vec<u8>> {
            let mut out: Vec<u8> = data.iter().rev().copied().collect();
            out.push(0xA5);
            Ok(out)
        }

        fn unprotect(&self, data: &[u8]) -> crate::Result<Vec<u8>> {
            match data.split_last() {
                Some((0xA5, rest)) => Ok(rest.iter().rev().copied().collect()),
                _ => Err(crate::Error::Platform("bad data".into())),
            }
        }
    }

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct Holder {
        key: Secret,
    }

    fn write(key: &str) -> String {
        toml::to_string(&Holder { key: key.into() }).unwrap()
    }

    #[test]
    fn base64_round_trip() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"\xff\x00\xfe", "/wD+"),
        ] {
            assert_eq!(base64::encode(bytes), text);
            assert_eq!(base64::decode(text).as_deref(), Some(bytes));
        }
        assert_eq!(base64::decode("Zg="), None);
        assert_eq!(base64::decode("Zg==Zg=="), None);
        assert_eq!(base64::decode("Z!=="), None);
    }

    #[test]
    fn written_encrypted_and_read_back() {
        scoped_protector(Some(Box::new(Reverse)));
        let text = write("abc123");
        assert!(text.contains("key = \"dpapi:"), "{text}");
        assert!(!text.contains("abc123"), "{text}");
        let back: Holder = toml::from_str(&text).unwrap();
        assert_eq!(back.key.expose(), "abc123");
        assert!(!back.key.needs_sealing());
        // Unchanged: the same encrypted text is written again.
        assert_eq!(toml::to_string(&back).unwrap(), text);
        scoped_protector(None);
    }

    #[test]
    fn plain_values_are_read_and_need_sealing() {
        scoped_protector(Some(Box::new(Reverse)));
        let back: Holder = toml::from_str("key = \"typed\"").unwrap();
        assert_eq!(back.key.expose(), "typed");
        assert!(back.key.needs_sealing());
        let empty: Holder = toml::from_str("key = \"\"").unwrap();
        assert!(!empty.key.needs_sealing());
        assert_eq!(write(""), "key = \"\"\n");
        scoped_protector(None);
    }

    #[test]
    fn unreadable_values_are_kept() {
        scoped_protector(Some(Box::new(Reverse)));
        let text = "key = \"dpapi:AAAA\"\n";
        let back: Holder = toml::from_str(text).unwrap();
        assert!(back.key.is_blank());
        assert_eq!(toml::to_string(&back).unwrap(), text);
        // Typed again, it is encrypted afresh.
        let typed = Holder { key: "new".into() };
        assert_ne!(toml::to_string(&typed).unwrap(), text);
        scoped_protector(None);
    }

    #[test]
    fn without_a_protector_values_stay_plain() {
        scoped_protector(None);
        assert_eq!(write("abc"), "key = \"abc\"\n");
        assert!(!Secret::new("abc").needs_sealing());
    }

    #[test]
    fn debug_hides_the_value() {
        let shown = format!(
            "{:?}",
            Holder {
                key: "abc123".into()
            }
        );
        assert!(!shown.contains("abc123"), "{shown}");
        assert!(shown.contains("<redacted>"), "{shown}");
    }
}
