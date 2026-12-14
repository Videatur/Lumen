//! Battle.net: the agent keeps its installed products in
//! `%ProgramData%\Battle.net\Agent\product.db`, a protocol-buffers
//! `ProductDb` message:
//!
//! ```text
//! ProductDb      { repeated ProductInstall product_installs = 1; … }
//! ProductInstall { string uid = 1; string product_code = 2; UserSettings settings = 3; … }
//! UserSettings   { string install_path = 1; … }
//! ```
//!
//! Only those three fields are read, with a minimal wire-format reader.
//! Games start through the client: `Battle.net.exe --exec="launch <CODE>"`,
//! where the launch code is not the product code ([`PRODUCTS`]).

/// An installed product of `product.db`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    /// `wow`, `wow_classic`, `battle.net`.
    pub uid: String,
    /// `wow`, `wowf`, `bna`, `agent`.
    pub product_code: String,
    pub install_path: String,
}

/// A product known to be a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Product {
    pub code: &'static str,
    pub name: &'static str,
    /// The code of `--exec="launch <CODE>"`.
    pub launch: &'static str,
    /// The game's executable, in the install folder or one level below
    /// (`_retail_\Wow.exe`): its icon.
    pub exe: &'static str,
}

const fn product(
    code: &'static str,
    name: &'static str,
    launch: &'static str,
    exe: &'static str,
) -> Product {
    Product {
        code,
        name,
        launch,
        exe,
    }
}

/// Battle.net's games, by product code.
pub const PRODUCTS: [Product; 23] = [
    product("anbs", "Diablo Immortal", "ANBS", "DiabloImmortal.exe"),
    product("auks", "Call of Duty", "AUKS", "cod.exe"),
    product("d3", "Diablo III", "D3", "Diablo III64.exe"),
    product("fen", "Diablo IV", "Fen", "Diablo IV.exe"),
    product("fore", "Call of Duty: Vanguard", "FORE", "Vanguard.exe"),
    product("gryphon", "Warcraft Rumble", "GRY", "WarcraftRumble.exe"),
    product(
        "heroes",
        "Heroes of the Storm",
        "Hero",
        "HeroesSwitcher_x64.exe",
    ),
    product("hs_beta", "Hearthstone", "WTCG", "Hearthstone.exe"),
    product(
        "lazarus",
        "Call of Duty: Modern Warfare II",
        "LAZR",
        "cod.exe",
    ),
    product(
        "odin",
        "Call of Duty: Modern Warfare",
        "ODIN",
        "ModernWarfare.exe",
    ),
    product("osi", "Diablo II: Resurrected", "OSI", "D2R.exe"),
    product("pro", "Overwatch 2", "Pro", "Overwatch.exe"),
    product(
        "rtro",
        "Blizzard Arcade Collection",
        "RTRO",
        "Blizzard Arcade Collection.exe",
    ),
    product("s1", "StarCraft: Remastered", "S1", "StarCraft.exe"),
    product("s2", "StarCraft II", "S2", "SC2Switcher_x64.exe"),
    product(
        "viper",
        "Call of Duty: Black Ops 4",
        "VIPR",
        "BlackOps4.exe",
    ),
    product("w3", "Warcraft III: Reforged", "W3", "Warcraft III.exe"),
    product(
        "wlby",
        "Crash Bandicoot 4: It's About Time",
        "WLBY",
        "CrashBandicoot4.exe",
    ),
    product("wow", "World of Warcraft", "WoW", "Wow.exe"),
    product(
        "wow_classic",
        "World of Warcraft Classic",
        "WoWC",
        "WowClassic.exe",
    ),
    product(
        "wow_classic_era",
        "World of Warcraft Classic Era",
        "WoWC",
        "WowClassic.exe",
    ),
    // The `_forever_` flavour of World of Warcraft; Battle.net lists its
    // launch options under `WoW`.
    product("wowf", "World of Warcraft", "WoW", "Wow.exe"),
    product(
        "zeus",
        "Call of Duty: Black Ops Cold War",
        "ZEUS",
        "BlackOpsColdWar.exe",
    ),
];

/// Products of the client itself, not games.
const NOT_GAMES: [&str; 5] = ["agent", "bna", "battle.net", "bdk", "bts"];

/// The game of a product code, if it is a known one.
pub fn known_product(code: &str) -> Option<&'static Product> {
    PRODUCTS.iter().find(|p| p.code.eq_ignore_ascii_case(code))
}

/// The client's own products (the agent, the app, its kit) are not games.
pub fn is_game(install: &Install) -> bool {
    !NOT_GAMES.iter().any(|n| {
        n.eq_ignore_ascii_case(&install.product_code) || n.eq_ignore_ascii_case(&install.uid)
    })
}

/// The arguments that start `launch` through the client.
pub fn launch_args(launch: &str) -> String {
    format!("--exec=\"launch {launch}\"")
}

/// The installed products of a `product.db`; empty if it does not parse.
pub fn parse_product_db(bytes: &[u8]) -> Vec<Install> {
    let mut installs = Vec::new();
    let mut reader = Reader(bytes);
    while let Some(field) = reader.field() {
        let Ok(field) = field else {
            break;
        };
        if let (1, Value::Bytes(message)) = field
            && let Some(install) = parse_install(message)
        {
            installs.push(install);
        }
    }
    installs
}

fn parse_install(bytes: &[u8]) -> Option<Install> {
    let (mut uid, mut product_code, mut install_path) = (None, None, None);
    let mut reader = Reader(bytes);
    while let Some(field) = reader.field() {
        match field.ok()? {
            (1, Value::Bytes(b)) => uid = Some(text(b)?),
            (2, Value::Bytes(b)) => product_code = Some(text(b)?),
            (3, Value::Bytes(settings)) => {
                let mut inner = Reader(settings);
                while let Some(field) = inner.field() {
                    if let (1, Value::Bytes(b)) = field.ok()? {
                        install_path = Some(text(b)?);
                    }
                }
            }
            _ => {}
        }
    }
    Some(Install {
        uid: uid?,
        product_code: product_code?,
        install_path: install_path.unwrap_or_default(),
    })
}

fn text(bytes: &[u8]) -> Option<String> {
    String::from_utf8(bytes.to_vec()).ok()
}

/// A field's value; numbers are not needed and not kept.
enum Value<'a> {
    Number,
    Bytes(&'a [u8]),
}

/// Reads the fields of one message.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    /// The next `(field number, value)`; `Some(Err)` on malformed input.
    fn field(&mut self) -> Option<Result<(u64, Value<'a>), ()>> {
        if self.0.is_empty() {
            return None;
        }
        Some(self.read_field())
    }

    fn read_field(&mut self) -> Result<(u64, Value<'a>), ()> {
        let key = self.varint()?;
        let number = key >> 3;
        let value = match key & 7 {
            0 => {
                self.varint()?;
                Value::Number
            }
            1 => {
                self.take(8)?;
                Value::Number
            }
            2 => {
                let len = usize::try_from(self.varint()?).map_err(|_| ())?;
                Value::Bytes(self.take(len)?)
            }
            5 => {
                self.take(4)?;
                Value::Number
            }
            _ => return Err(()),
        };
        Ok((number, value))
    }

    fn varint(&mut self) -> Result<u64, ()> {
        let mut value = 0u64;
        for (i, &byte) in self.0.iter().enumerate().take(10) {
            value |= u64::from(byte & 0x7f) << (7 * i);
            if byte & 0x80 == 0 {
                self.0 = &self.0[i + 1..];
                return Ok(value);
            }
        }
        Err(())
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], ()> {
        if len > self.0.len() {
            return Err(());
        }
        let (head, tail) = self.0.split_at(len);
        self.0 = tail;
        Ok(head)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(field: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![(field << 3) | 2];
        let mut len = payload.len();
        loop {
            #[allow(clippy::cast_possible_truncation, reason = "seven bits")]
            let byte = (len & 0x7f) as u8;
            len >>= 7;
            if len == 0 {
                out.push(byte);
                break;
            }
            out.push(byte | 0x80);
        }
        out.extend_from_slice(payload);
        out
    }

    fn install(uid: &str, code: &str, path: &str) -> Vec<u8> {
        let mut settings = bytes(1, path.as_bytes());
        settings.extend([0x18, 0x00, 0x20, 0x00]); // numbers to skip
        let mut message = bytes(1, uid.as_bytes());
        message.extend(bytes(2, code.as_bytes()));
        message.extend(bytes(3, &settings));
        message.extend([0x2d, 1, 2, 3, 4]); // a fixed32 to skip
        bytes(1, &message)
    }

    #[test]
    fn reads_installs_and_skips_the_client() {
        let mut db = install("agent", "agent", "C:/ProgramData/Battle.net/Agent");
        db.extend(install(
            "battle.net",
            "bna",
            "C:/Program Files (x86)/Battle.net",
        ));
        // A long path: a two-byte length.
        let long = format!("D:/{}", "x".repeat(200));
        db.extend(install("wowf", "wowf", &long));
        db.extend(bytes(2, b"other top-level field"));
        let installs = parse_product_db(&db);
        assert_eq!(installs.len(), 3);
        assert_eq!(installs[2].install_path, long);
        let games: Vec<_> = installs.iter().filter(|i| is_game(i)).collect();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].product_code, "wowf");
        let product = known_product("WOWF").unwrap();
        assert_eq!(product.name, "World of Warcraft");
        assert_eq!(launch_args(product.launch), "--exec=\"launch WoW\"");
        assert!(known_product("nope").is_none());
    }

    #[test]
    fn malformed_input_stops_cleanly() {
        let mut db = install("wow", "wow", "D:/World of Warcraft");
        let whole = db.clone();
        db.truncate(db.len() - 3);
        assert!(parse_product_db(&db).is_empty());
        assert!(parse_product_db(&[0xff; 12]).is_empty());
        assert!(parse_product_db(&[]).is_empty());
        assert_eq!(parse_product_db(&whole).len(), 1);
    }

    #[test]
    fn product_codes_are_unique_and_sorted() {
        assert!(PRODUCTS.is_sorted_by_key(|p| p.code));
        let mut codes: Vec<_> = PRODUCTS.iter().map(|p| p.code).collect();
        codes.dedup();
        assert_eq!(codes.len(), PRODUCTS.len());
    }
}
