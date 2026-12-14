#![allow(clippy::unnecessary_wraps)]

use std::sync::Mutex;

use super::*;
use crate::i18n::scoped;

fn command(raw: &str) -> Option<(Option<&'static str>, &'static str, String)> {
    parse_command(raw).map(|c| (c.source.map(|l| l.code), c.target.code, c.text))
}

fn to(code: &'static str) -> Option<(Option<&'static str>, &'static str, String)> {
    Some((None, code, String::new()))
}

fn from(
    source: &'static str,
    target: &'static str,
) -> Option<(Option<&'static str>, &'static str, String)> {
    Some((Some(source), target, String::new()))
}

#[test]
fn italian_commands() {
    let _it = scoped(Lang::It);
    assert_eq!(command("traduci in inglese"), to("en"));
    assert_eq!(command("Traduci in Inglese "), to("en"));
    assert_eq!(command("traduci inglese"), to("en"));
    assert_eq!(command("traduci in ingles"), to("en"));
    assert_eq!(command("traduci dall'inglese"), from("en", "it"));
    assert_eq!(command("traduci dall’inglese"), from("en", "it"));
    assert_eq!(
        command("traduci dal francese all'inglese"),
        from("fr", "en")
    );
    assert_eq!(command("traduci dal francese in tedesco"), from("fr", "de"));
    assert_eq!(command("traduci in spagnolo dal tedesco"), from("de", "es"));
    assert_eq!(command("traduci in giapponese"), to("ja"));
    assert_eq!(command("traduci in en"), to("en"));
    assert_eq!(command("translate to german"), to("de"));
    assert_eq!(command("translate from english"), from("en", "it"));
    assert_eq!(command("traduci dall'italiano"), from("it", "en"));
    assert_eq!(command("traduci"), None);
    assert_eq!(command("traduci ciao"), None);
    assert_eq!(command("traducibile in inglese"), None);
    assert_eq!(command("inglese"), None);
}

#[test]
fn text_after_the_command() {
    let _it = scoped(Lang::It);
    assert_eq!(
        command("traduci in inglese ciao come stai?"),
        Some((None, "en", "ciao come stai?".into()))
    );
    assert_eq!(
        command("traduci in inglese: buongiorno"),
        Some((None, "en", "buongiorno".into()))
    );
    // A second language needs a direction word.
    assert_eq!(
        command("traduci in inglese italia è bella"),
        Some((None, "en", "italia è bella".into()))
    );
    let _en = scoped(Lang::En);
    assert_eq!(
        command("translate to italian hi there"),
        Some((None, "it", "hi there".into()))
    );
    assert_eq!(command("translate hi there"), None);
}

#[test]
fn inflected_language_names() {
    for (lang, raw, expected) in [
        (Lang::De, "übersetze ins Englische", to("en")),
        (
            Lang::De,
            "übersetzen aus dem Französischen",
            from("fr", "de"),
        ),
        (Lang::Pl, "przetłumacz na angielski", to("en")),
        (Lang::Pl, "przetłumacz z angielskiego", from("en", "pl")),
        (Lang::Fi, "käännä englanniksi", to("en")),
        (Lang::Fi, "käännä englannista", from("en", "fi")),
        (Lang::Hu, "fordítsd angolra", to("en")),
        (Lang::Hu, "fordítsd angolról", from("en", "hu")),
        (Lang::Et, "tõlgi inglise keelde", to("en")),
        (Lang::Et, "tõlgi inglise keelest", from("en", "et")),
        (Lang::Lt, "išversk į anglų kalbą", to("en")),
        (Lang::Lv, "tulko uz angļu valodu", to("en")),
        (Lang::Cs, "přelož do angličtiny", to("en")),
        (Lang::Sl, "prevedi v angleščino", to("en")),
        (Lang::El, "μετάφρασε στα αγγλικά", to("en")),
        (Lang::Bg, "преведи на английски", to("en")),
        (Lang::Fr, "traduis en anglais", to("en")),
        (Lang::Fr, "traduire de l'anglais", from("en", "fr")),
        (Lang::Es, "traduce al inglés", to("en")),
        (Lang::Es, "traducir del inglés", from("en", "es")),
        (Lang::Pt, "traduzir para o inglês", to("en")),
        (Lang::Nl, "vertaal naar het Engels", to("en")),
        (Lang::Nl, "vertaal uit het Engels", from("en", "nl")),
        (Lang::Ro, "tradu în limba engleză", to("en")),
        (Lang::Sv, "översätt till engelska", to("en")),
        (Lang::Da, "oversæt til engelsk", to("en")),
        (Lang::Mt, "ittraduċi għall-Ingliż", to("en")),
        (Lang::Ga, "aistrigh go Béarla", to("en")),
        (Lang::Ga, "aistrigh ó Bhéarla", from("en", "ga")),
        (Lang::Hr, "prevedi na engleski", to("en")),
        (Lang::Sk, "prelož do angličtiny", to("en")),
    ] {
        let _lang = scoped(lang);
        assert_eq!(command(raw), expected, "{raw}");
    }
}

#[test]
fn labels() {
    let _it = scoped(Lang::It);
    let label = |raw| parse_command(raw).map(|c| c.label());
    assert_eq!(
        label("traduci in inglese").as_deref(),
        Some("Rileva lingua → Inglese")
    );
    assert_eq!(
        label("traduci dall'inglese").as_deref(),
        Some("Inglese → Italiano")
    );
}

#[test]
fn every_language_has_a_name_in_every_language() {
    for language in Language::all() {
        for lang in Lang::ALL {
            assert!(!language.name_in(lang).is_empty());
        }
        assert_eq!(
            Language::by_code(language.code).map(|l| l.code),
            Some(language.code)
        );
    }
    assert_eq!(Language::by_code("zh-Hans").map(|l| l.code), Some("zh"));
    assert_eq!(Language::by_code("nb").map(|l| l.code), Some("no"));
    for lang in Lang::ALL {
        assert_eq!(Language::of_lang(lang).code, lang.code());
    }
}

/// Answers the requests in order and records them.
struct Fake {
    answers: Mutex<Vec<Result<Vec<u8>>>>,
    urls: Mutex<Vec<String>>,
}

impl Fake {
    fn new(answers: Vec<Result<Vec<u8>>>) -> Self {
        Self {
            answers: Mutex::new(answers),
            urls: Mutex::default(),
        }
    }

    fn next(&self, url: &str) -> Result<Vec<u8>> {
        self.urls.lock().unwrap().push(url.to_owned());
        self.answers.lock().unwrap().remove(0)
    }
}

impl HttpClient for Fake {
    fn get(&self, url: &str) -> Result<Vec<u8>> {
        self.next(url)
    }

    fn post(&self, url: &str, headers: &[(&str, &str)], body: &[u8]) -> Result<Vec<u8>> {
        assert!(
            headers
                .iter()
                .any(|(n, _)| *n == "Ocp-Apim-Subscription-Key")
        );
        assert!(std::str::from_utf8(body).unwrap().contains("\"Text\""));
        self.next(url)
    }
}

fn request(raw: &str) -> Request {
    let command = parse_command(raw).unwrap();
    super::request(&command, &command.text)
}

const AZURE: &[u8] = br#"[{"detectedLanguage":{"language":"it","score":1.0},"translations":[{"text":"Hello","to":"en"}]}]"#;
const MYMEMORY: &[u8] = br#"{"responseData":{"translatedText":"Hello"},"responseStatus":200}"#;

#[test]
fn azure_with_a_key() {
    let _it = scoped(Lang::It);
    let service = TranslateService::new(TranslateConfig {
        azure_key: "k".into(),
        azure_region: "westeurope".into(),
        ..TranslateConfig::default()
    });
    let http = Fake::new(vec![Ok(AZURE.to_vec())]);
    let request = request("traduci in inglese ciao");
    assert_eq!(service.lookup(&request), (Lookup::Pending, true));
    let Lookup::Ready(translation) = service.fetch(&http, &request) else {
        panic!("not translated");
    };
    assert_eq!(translation.text, "Hello");
    assert_eq!(translation.detected.map(|l| l.code), Some("it"));
    assert_eq!(translation.provider, Provider::Azure);
    assert_eq!(
        http.urls.lock().unwrap()[0],
        "https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&to=en"
    );
    // Served from the cache.
    assert!(matches!(
        service.lookup(&request),
        (Lookup::Ready(_), false)
    ));
}

#[test]
fn mymemory_without_a_key_and_azure_key_refused() {
    let _it = scoped(Lang::It);
    let http = Fake::new(vec![Ok(MYMEMORY.to_vec())]);
    let service = TranslateService::new(TranslateConfig::default());
    let Lookup::Ready(translation) = service.fetch(&http, &request("traduci in inglese ciao"))
    else {
        panic!("not translated");
    };
    assert_eq!(translation.provider, Provider::MyMemory);
    assert_eq!(
        http.urls.lock().unwrap()[0],
        "https://api.mymemory.translated.net/get?q=ciao&langpair=it%7Cen"
    );

    let service = TranslateService::new(TranslateConfig {
        azure_key: "wrong".into(),
        ..TranslateConfig::default()
    });
    let http = Fake::new(vec![Err(Error::Http {
        status: 401,
        url: String::new(),
    })]);
    assert_eq!(
        service.fetch(&http, &request("traduci dall'inglese hello")),
        Lookup::Failed(text().invalid_key.to_owned())
    );
    // Nothing went to MyMemory.
    assert_eq!(http.urls.lock().unwrap().len(), 1);
    assert!(http.urls.lock().unwrap()[0].ends_with("to=it&from=en"));
}

#[test]
fn azure_failures_are_not_sent_to_mymemory() {
    let _it = scoped(Lang::It);
    let service = TranslateService::new(TranslateConfig {
        azure_key: "k".into(),
        ..TranslateConfig::default()
    });
    let http = Fake::new(vec![Err(Error::Http {
        status: 503,
        url: String::new(),
    })]);
    assert!(matches!(
        service.fetch(&http, &request("traduci in inglese ciao")),
        Lookup::Failed(_)
    ));
    let urls = http.urls.lock().unwrap();
    assert_eq!(urls.len(), 1);
    assert!(urls[0].starts_with("https://api.cognitive.microsofttranslator.com/"));
}

#[test]
fn mymemory_limit_and_failures() {
    let _it = scoped(Lang::It);
    let service = TranslateService::new(TranslateConfig::default());
    let quota = br#"{"responseData":{"translatedText":"MYMEMORY WARNING: YOU USED ALL AVAILABLE FREE TRANSLATIONS FOR TODAY"},"quotaFinished":true,"responseStatus":"429"}"#;
    let http = Fake::new(vec![Ok(quota.to_vec())]);
    let request = request("traduci in inglese ciao");
    assert_eq!(service.fetch(&http, &request), Lookup::LimitReached);
    // Not asked again right away.
    assert_eq!(service.lookup(&request), (Lookup::LimitReached, false));
    // Nothing to translate yet.
    let empty = super::request(&parse_command("traduci in inglese").unwrap(), "  ");
    assert_eq!(service.lookup(&empty), (Lookup::Pending, false));
}
