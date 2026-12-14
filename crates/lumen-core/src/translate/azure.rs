//! Microsoft Azure AI Translator, text translation v3:
//! <https://learn.microsoft.com/azure/ai-services/translator/text-translation/reference/v3/translate>.

use serde::Deserialize;

use super::{Language, Provider, Request, Translation};
use crate::error::{Error, Result};
use crate::platform::HttpClient;

pub(super) const HOST_URL: &str = "https://api.cognitive.microsofttranslator.com/";

pub(super) fn url(request: &Request) -> String {
    let mut url = format!(
        "{HOST_URL}translate?api-version=3.0&to={}",
        request.target.azure
    );
    if let Some(source) = request.source {
        url.push_str("&from=");
        url.push_str(source.azure);
    }
    url
}

pub(super) fn body(text: &str) -> Vec<u8> {
    serde_json::json!([{ "Text": text }])
        .to_string()
        .into_bytes()
}

#[derive(Deserialize)]
struct Item {
    #[serde(rename = "detectedLanguage")]
    detected: Option<Detected>,
    translations: Vec<Text>,
}

#[derive(Deserialize)]
struct Detected {
    language: String,
}

#[derive(Deserialize)]
struct Text {
    text: String,
}

pub(super) fn parse(body: &[u8]) -> Result<Translation> {
    let items: Vec<Item> = serde_json::from_slice(body)
        .map_err(|e| Error::Platform(format!("unexpected Azure Translator answer: {e}")))?;
    let item = items
        .into_iter()
        .next()
        .ok_or_else(|| Error::Platform("empty Azure Translator answer".into()))?;
    let text = item
        .translations
        .into_iter()
        .next()
        .ok_or_else(|| Error::Platform("Azure Translator answer without text".into()))?
        .text;
    Ok(Translation {
        text,
        detected: item.detected.and_then(|d| Language::by_code(&d.language)),
        provider: Provider::Azure,
    })
}

pub(super) fn translate(
    http: &dyn HttpClient,
    key: &str,
    region: &str,
    request: &Request,
    text: &str,
) -> Result<Translation> {
    let mut headers = vec![
        ("Ocp-Apim-Subscription-Key", key),
        ("Content-Type", "application/json; charset=UTF-8"),
    ];
    if !region.is_empty() {
        headers.push(("Ocp-Apim-Subscription-Region", region));
    }
    let answer = http.post(&url(request), &headers, &body(text))?;
    let mut translation = parse(&answer)?;
    if request.source.is_some() {
        translation.detected = None;
    }
    Ok(translation)
}
