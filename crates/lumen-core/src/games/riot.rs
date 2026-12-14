//! Riot Games: each game has an `Uninstall` key named
//! `Riot Game <product>.<patchline>` (`Riot Game league_of_legends.live`)
//! and starts through the Riot Client:
//! `RiotClientServices.exe --launch-product=<product> --launch-patchline=<patchline>`.

/// A Riot product and its patchline, from an `Uninstall` key name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiotProduct {
    pub product: String,
    pub patchline: String,
}

/// The product of a `Riot Game <product>.<patchline>` key name; `None`
/// for other keys, the Riot Client itself and Vanguard (the anti-cheat).
pub fn parse_key_name(name: &str) -> Option<RiotProduct> {
    let rest = name.strip_prefix("Riot Game ")?;
    let (product, patchline) = rest.rsplit_once('.')?;
    let valid = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    let lower = product.to_ascii_lowercase();
    if !valid(product) || !valid(patchline) || lower == "riot_client" || lower.contains("vanguard")
    {
        return None;
    }
    Some(RiotProduct {
        product: product.to_owned(),
        patchline: patchline.to_owned(),
    })
}

/// The arguments that start `product` through the Riot Client.
pub fn launch_args(product: &RiotProduct) -> String {
    format!(
        "--launch-product={} --launch-patchline={}",
        product.product, product.patchline
    )
}

/// The program of a command line: its first quoted or space-separated
/// token (`"C:\Riot Games\Riot Client\RiotClientServices.exe" --uninstall…`).
pub fn program_of_command(command: &str) -> Option<&str> {
    let command = command.trim();
    let program = if let Some(quoted) = command.strip_prefix('"') {
        &quoted[..quoted.find('"')?]
    } else {
        command.split_whitespace().next()?
    };
    (!program.is_empty()).then_some(program)
}

/// `rc_default` of `RiotClientInstalls.json`: the Riot Client.
pub fn default_client(json: &str) -> Option<String> {
    let value: serde_json::Value =
        serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    value
        .get("rc_default")
        .or_else(|| value.get("rc_live"))?
        .as_str()
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names() {
        let lol = parse_key_name("Riot Game league_of_legends.live").unwrap();
        assert_eq!(lol.product, "league_of_legends");
        assert_eq!(lol.patchline, "live");
        assert_eq!(
            launch_args(&lol),
            "--launch-product=league_of_legends --launch-patchline=live"
        );
        assert!(parse_key_name("Riot Game teamfighttactics.live").is_some());
        assert!(parse_key_name("Riot Game valorant.pbe").is_some());
        assert!(parse_key_name("Riot Game Riot_Client.").is_none());
        assert!(parse_key_name("Riot Game Riot_Client.live").is_none());
        assert!(parse_key_name("Riot Vanguard").is_none());
        assert!(parse_key_name("Riot Game vanguard.live").is_none());
        assert!(parse_key_name("Riot Game evil\" --x.live").is_none());
        assert!(parse_key_name("Steam App 1").is_none());
    }

    #[test]
    fn programs_and_client() {
        assert_eq!(
            program_of_command(
                r#""C:\Riot Games\Riot Client\RiotClientServices.exe" --uninstall-product=x"#
            ),
            Some(r"C:\Riot Games\Riot Client\RiotClientServices.exe")
        );
        assert_eq!(program_of_command(r"C:\a.exe /x"), Some(r"C:\a.exe"));
        assert_eq!(program_of_command("\"unterminated"), None);
        assert_eq!(program_of_command("  "), None);
        assert_eq!(
            default_client(
                r#"{"rc_default": "C:/Riot Games/Riot Client/RiotClientServices.exe", "rc_live": "x"}"#
            )
            .as_deref(),
            Some("C:/Riot Games/Riot Client/RiotClientServices.exe")
        );
        assert_eq!(default_client("[]"), None);
    }
}
