//! `fetch`, with TMA Cloud's error messages kept for the person to read.

use std::sync::OnceLock;

use serde::de::DeserializeOwned;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{RequestInit, Response};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// `None` when no answer came at all.
    pub status: Option<u16>,
    pub message: String,
}

impl Error {
    pub(crate) fn local(message: impl Into<String>) -> Self {
        Self { status: None, message: message.into() }
    }

    /// Whether the same request may work later: no answer came, the server is busy or starting, or the person
    /// signs in again.
    pub fn may_pass(&self) -> bool {
        self.status.is_none_or(|status| status == 401 || status == 429 || status >= 500)
    }

    /// Whether TMA Cloud may have done what was asked all the same: the answer was lost, or a proxy gave up on it.
    pub(crate) fn unanswered(&self) -> bool {
        self.status.is_none_or(|status| status >= 500)
    }

    /// Someone else changed or holds the file.
    pub fn is_conflict(&self) -> bool {
        self.status == Some(409)
    }
}

pub(crate) enum Body<'a> {
    None,
    /// Sent even while the page closes.
    LastWords,
    Form(&'a web_sys::FormData),
    Json(&'a str),
}

pub(crate) async fn send(method: &str, path: &str, body: Body<'_>) -> Result<Response, Error> {
    let init = RequestInit::new();
    init.set_method(method);
    let headers = web_sys::Headers::new().map_err(|_| Error::local("The request couldn't be made."))?;
    // TMA Cloud refuses a change without this header, which another site can't add.
    let _ = headers.set("X-Requested-With", "XMLHttpRequest");
    let _ = headers.set("X-TMA-Device", device());
    init.set_headers(&headers);
    match body {
        Body::None => {}
        Body::LastWords => {
            let _ = js_sys::Reflect::set(&init, &"keepalive".into(), &JsValue::TRUE);
        }
        Body::Form(form) => init.set_body(form),
        Body::Json(text) => {
            let _ = headers.set("Content-Type", "application/json");
            init.set_body(&text.into());
        }
    }
    let window = web_sys::window().ok_or_else(|| Error::local("There is no page."))?;
    let answer = JsFuture::from(window.fetch_with_str_and_init(path, &init))
        .await
        .map_err(|_| Error::local("TMA Cloud can't be reached."))?;
    let response: Response = answer.dyn_into().map_err(|_| Error::local("TMA Cloud gave no answer."))?;
    if response.ok() { Ok(response) } else { Err(refusal(response).await) }
}

async fn refusal(response: Response) -> Error {
    #[derive(serde::Deserialize)]
    struct Refusal {
        message: Option<String>,
        error: Option<String>,
    }
    let status = response.status();
    let said = json::<Refusal>(response).await.ok().and_then(|r| r.message.or(r.error));
    let message = match status {
        401 => "You are signed out. Sign in to TMA Cloud in another tab, then try again.".into(),
        _ => said.unwrap_or_else(|| format!("TMA Cloud answered with error {status}.")),
    };
    Error { status: Some(status), message }
}

/// This tab, so a second one of the same person can't take its edit lock. TMA Cloud shows a lock whose
/// device starts with `browser-` as held in the browser.
fn device() -> &'static str {
    static DEVICE: OnceLock<String> = OnceLock::new();
    DEVICE.get_or_init(|| {
        let random = || (js_sys::Math::random() * f64::from(u32::MAX)) as u32;
        format!("browser-{:08x}{:08x}", random(), random())
    })
}

pub(crate) async fn json<T: DeserializeOwned>(response: Response) -> Result<T, Error> {
    let unread = |_| Error::local("TMA Cloud's answer couldn't be read.");
    let text = JsFuture::from(response.text().map_err(unread)?).await.map_err(unread)?;
    serde_json::from_str(&text.as_string().unwrap_or_default())
        .map_err(|_| Error::local("TMA Cloud's answer couldn't be read."))
}

pub(crate) async fn bytes(response: Response) -> Result<Vec<u8>, Error> {
    let cut = |_| Error::local("The download was cut off.");
    let buffer = JsFuture::from(response.array_buffer().map_err(cut)?).await.map_err(cut)?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_may_pass_is_tried_again() {
        let error = |status| Error { status, message: String::new() };
        for status in [None, Some(401), Some(429), Some(503)] {
            assert!(error(status).may_pass(), "{status:?}");
        }
        for status in [400, 403, 404, 409, 413, 422] {
            assert!(!error(Some(status)).may_pass(), "{status}");
        }
        assert!(error(None).unanswered() && error(Some(504)).unanswered());
        assert!(!error(Some(401)).unanswered() && !error(Some(409)).unanswered(), "surely not stored");
    }
}
