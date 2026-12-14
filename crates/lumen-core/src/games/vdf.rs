//! Valve's `KeyValues` text format, as written by Steam in
//! `libraryfolders.vdf` and `appmanifest_*.acf`:
//!
//! ```text
//! "AppState"
//! {
//!     "appid"     "1888930"
//!     "name"      "The Last of Us™ Part I"
//! }
//! ```
//!
//! Keys and values are quoted strings (`\\`, `\"`, `\n`, `\t` escapes) or
//! bare words; a key is followed by a value or by a `{ … }` block of
//! further pairs. `//` starts a comment. Conditionals (`[$WIN32]`) are
//! skipped.

/// A value: text, or a block of key/value pairs in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vdf {
    Text(String),
    Block(Vec<(String, Vdf)>),
}

impl Vdf {
    /// The value of the first `key` (any case) of a block.
    pub fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Block(pairs) => pairs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Self::Text(_) => None,
        }
    }

    /// The text of a value; `None` for a block.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Block(_) => None,
        }
    }

    /// The text of the first `key` of a block.
    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    /// The pairs of a block (none for a text).
    pub fn pairs(&self) -> &[(String, Self)] {
        match self {
            Self::Block(pairs) => pairs,
            Self::Text(_) => &[],
        }
    }
}

/// Why a document could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VdfError(pub &'static str);

impl std::fmt::Display for VdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid VDF: {}", self.0)
    }
}

/// Deepest nesting accepted: guards the stack against a crafted file.
const MAX_DEPTH: usize = 32;

/// Parses a whole document: the top-level pairs as a block.
pub fn parse(text: &str) -> Result<Vdf, VdfError> {
    let mut tokens = Tokens {
        rest: text.trim_start_matches('\u{feff}'),
    };
    let pairs = block(&mut tokens, 0, false)?;
    Ok(Vdf::Block(pairs))
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Open,
    Close,
    Text(String),
}

struct Tokens<'a> {
    rest: &'a str,
}

impl Tokens<'_> {
    fn next(&mut self) -> Result<Option<Token>, VdfError> {
        loop {
            self.rest = self.rest.trim_start();
            if let Some(comment) = self.rest.strip_prefix("//") {
                self.rest = comment.find('\n').map_or("", |end| &comment[end..]);
                continue;
            }
            // Platform conditionals: `"key" "value" [$WIN32]`.
            if self.rest.starts_with("[$") || self.rest.starts_with("[!$") {
                self.rest = self.rest.find(']').map_or("", |end| &self.rest[end + 1..]);
                continue;
            }
            break;
        }
        let mut chars = self.rest.chars();
        let Some(first) = chars.next() else {
            return Ok(None);
        };
        match first {
            '{' => {
                self.rest = &self.rest[1..];
                Ok(Some(Token::Open))
            }
            '}' => {
                self.rest = &self.rest[1..];
                Ok(Some(Token::Close))
            }
            '"' => {
                let mut text = String::new();
                let mut escaped = false;
                for (i, c) in self.rest[1..].char_indices() {
                    if escaped {
                        text.push(match c {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        });
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '"' {
                        self.rest = &self.rest[1 + i + 1..];
                        return Ok(Some(Token::Text(text)));
                    } else {
                        text.push(c);
                    }
                }
                Err(VdfError("unterminated string"))
            }
            _ => {
                let end = self
                    .rest
                    .find(|c: char| c.is_whitespace() || c == '{' || c == '}' || c == '"')
                    .unwrap_or(self.rest.len());
                let word = self.rest[..end].to_owned();
                self.rest = &self.rest[end..];
                Ok(Some(Token::Text(word)))
            }
        }
    }
}

/// Pairs up to the closing brace (`nested`) or the end of the text.
fn block(
    tokens: &mut Tokens<'_>,
    depth: usize,
    nested: bool,
) -> Result<Vec<(String, Vdf)>, VdfError> {
    if depth > MAX_DEPTH {
        return Err(VdfError("nested too deeply"));
    }
    let mut pairs = Vec::new();
    loop {
        let key = match tokens.next()? {
            None if nested => return Err(VdfError("missing closing brace")),
            None => return Ok(pairs),
            Some(Token::Close) if nested => return Ok(pairs),
            Some(Token::Close) => return Err(VdfError("unexpected closing brace")),
            Some(Token::Open) => return Err(VdfError("block without a key")),
            Some(Token::Text(key)) => key,
        };
        let value = match tokens.next()? {
            Some(Token::Text(text)) => Vdf::Text(text),
            Some(Token::Open) => Vdf::Block(block(tokens, depth + 1, true)?),
            Some(Token::Close) | None => return Err(VdfError("key without a value")),
        };
        pairs.push((key, value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_blocks_escapes_and_comments() {
        let doc = parse(
            "\u{feff}// written by Steam\n\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"say \\\"hi\\\"\"\n\t\t\"apps\" { \"228980\" \"1\" \"1888930\" \"2\" }\n\t}\n\tbare word\n}\n",
        )
        .unwrap();
        let root = doc.get("LibraryFolders").unwrap();
        let first = root.get("0").unwrap();
        assert_eq!(first.str("path"), Some(r"C:\Program Files (x86)\Steam"));
        assert_eq!(first.str("label"), Some("say \"hi\""));
        let apps: Vec<_> = first
            .get("apps")
            .unwrap()
            .pairs()
            .iter()
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(apps, ["228980", "1888930"]);
        assert_eq!(root.str("bare"), Some("word"));
        assert_eq!(first.get("apps").unwrap().as_str(), None);
    }

    #[test]
    fn conditionals_are_skipped() {
        let doc = parse("\"a\" { \"k\" \"v\" [$WIN32] \"k2\" \"v2\" [!$X360] }").unwrap();
        let a = doc.get("a").unwrap();
        assert_eq!(a.str("k"), Some("v"));
        assert_eq!(a.str("k2"), Some("v2"));
    }

    #[test]
    fn malformed_documents() {
        assert!(parse("\"a\" { \"k\" \"v\"").is_err());
        assert!(parse("\"a\" \"unterminated").is_err());
        assert!(parse("}").is_err());
        assert!(parse("\"key\"").is_err());
        let deep = "\"k\" {".repeat(MAX_DEPTH + 2);
        assert!(parse(&deep).is_err());
        assert_eq!(parse("").unwrap(), Vdf::Block(Vec::new()));
    }
}
