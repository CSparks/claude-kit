//! One request to the server: its data, or why there is none.

use leptos::prelude::window;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, RequestInit, Response};

#[derive(Clone, PartialEq, Debug)]
pub struct Refusal {
    /// The server's word for the reason; none when no answer of the server says one.
    pub code: Option<String>,
    pub message: String,
}

impl Refusal {
    /// The server's own words, or `otherwise` when it was not the server that refused.
    pub fn told(self, otherwise: &str) -> String {
        if self.code.is_some() { self.message } else { otherwise.to_string() }
    }
}

impl From<JsValue> for Refusal {
    fn from(error: JsValue) -> Refusal {
        let message = error.dyn_ref::<js_sys::Error>().map_or_else(|| "request failed".to_string(), |error| String::from(error.message()));
        Refusal { code: None, message }
    }
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: T,
}

/// What the text of an answer with this status says.
fn read<T: DeserializeOwned>(status: u16, text: &str) -> Result<T, Refusal> {
    if (200..300).contains(&status) {
        let told = serde_json::from_str::<Envelope<T>>(text);
        return told.map(|envelope| envelope.data).map_err(|why| Refusal { code: None, message: format!("the answer of the server could not be read: {why}") });
    }
    let body: Value = serde_json::from_str(text).unwrap_or_default();
    let word = |name: &str| body["error"][name].as_str().map(str::to_string);
    let message = word("message").unwrap_or_else(|| format!("request failed ({status})"));
    Err(Refusal { code: Some(word("code").unwrap_or_else(|| "error".to_string())), message })
}

/// `path` follows `/api`.
pub async fn send<T: DeserializeOwned>(method: &str, path: &str, body: Option<Value>) -> Result<T, Refusal> {
    let (init, headers) = (RequestInit::new(), Headers::new()?);
    headers.set("content-type", "application/json")?;
    init.set_method(method);
    init.set_headers(&headers);
    if let Some(body) = body {
        init.set_body(&body.to_string().into());
    }
    let answer: Response = JsFuture::from(window().fetch_with_str_and_init(&format!("/api{path}"), &init)).await?.dyn_into()?;
    let text = JsFuture::from(answer.text()?).await?.as_string().unwrap_or_default();
    read(answer.status(), &text)
}

/// `path` with each named value that is not empty.
pub fn with_query(path: &str, values: &[(&str, &str)]) -> String {
    let given: Vec<String> = values.iter().filter(|(_, value)| !value.is_empty()).map(|(name, value)| format!("{name}={}", encoded(value))).collect();
    if given.is_empty() { path.to_string() } else { format!("{path}?{}", given.join("&")) }
}

pub fn encoded(text: &str) -> String {
    js_sys::encode_uri_component(text).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_its_data_or_the_words_of_the_refusal() {
        assert_eq!(read::<Vec<u8>>(200, r#"{"data":[1,2],"meta":{}}"#), Ok(vec![1, 2]));
        let refused = |status, text| read::<Value>(status, text).unwrap_err();
        let own = refused(422, r#"{"error":{"code":"evidence_floor","message":"no evidence"}}"#);
        assert_eq!((own.code.as_deref(), own.clone().told("failed").as_str()), (Some("evidence_floor"), "no evidence"));
        assert_eq!(refused(502, "<html>").message, "request failed (502)");
        assert_eq!(refused(200, "<html>").told("failed"), "failed");
    }
}
