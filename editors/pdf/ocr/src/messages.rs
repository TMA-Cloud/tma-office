//! One plain object per message, whose `type` says what it is.

use js_sys::{Object, Reflect, Uint8Array};
use pdfcraft_ocr::{Ocr, lines_to_json};
use wasm_bindgen::{JsCast as _, JsValue};

/// PdfCraft checks the models it downloads, and draws the pages itself; this only stops a mistake.
const MAX_BYTES: u32 = 1 << 30;

pub fn ready() -> JsValue {
    object("ready", &[])
}

#[derive(Default)]
pub struct Reader {
    /// Once the page has sent the models.
    ocr: Option<Ocr>,
}

impl Reader {
    pub fn answer(&mut self, asked: &JsValue) -> JsValue {
        let id = field(asked, "id");
        let answer = match field(asked, "type").as_string().as_deref() {
            Some("models") => self.load(asked).map(|()| object("loaded", &[])),
            Some("page") => self.read(asked).map(|lines| object("lines", &[("id", &id), ("lines", &lines.into())])),
            _ => Err("this worker doesn't know that message".into()),
        };
        answer.unwrap_or_else(|error| object("failed", &[("id", &id), ("error", &error.into())]))
    }

    fn load(&mut self, asked: &JsValue) -> Result<(), String> {
        let ocr = Ocr::from_bytes(bytes(asked, "detection")?, bytes(asked, "recognition")?);
        self.ocr = Some(ocr.map_err(|e| e.to_string())?);
        Ok(())
    }

    fn read(&self, asked: &JsValue) -> Result<String, String> {
        let ocr = self.ocr.as_ref().ok_or("the models haven't come yet")?;
        let (width, height, pixels) = (side(asked, "width")?, side(asked, "height")?, bytes(asked, "pixels")?);
        // Four bytes to a pixel.
        if u64::from(width) * u64::from(height) * 4 != pixels.len() as u64 {
            return Err("the picture isn't as large as it says".into());
        }
        let lines = ocr.recognize(&pixels, width, height).map_err(|e| e.to_string())?;
        Ok(lines_to_json(&lines))
    }
}

fn side(asked: &JsValue, name: &str) -> Result<u32, String> {
    let side = field(asked, name).as_f64().filter(|side| (1.0..=f64::from(u16::MAX)).contains(side));
    side.map(|side| side as u32).ok_or_else(|| format!("the {name} isn't one of a page"))
}

fn bytes(asked: &JsValue, name: &str) -> Result<Vec<u8>, String> {
    let value = field(asked, name);
    let array: &Uint8Array = value.dyn_ref().filter(|array: &&Uint8Array| array.length() <= MAX_BYTES).ok_or(name)?;
    Ok(array.to_vec())
}

fn field(object: &JsValue, name: &str) -> JsValue {
    Reflect::get(object, &name.into()).unwrap_or_default()
}

fn object(kind: &str, fields: &[(&str, &JsValue)]) -> JsValue {
    let object = Object::new();
    // Setting a field of a new, plain object can't fail.
    let _ = Reflect::set(&object, &"type".into(), &kind.into());
    for (name, value) in fields {
        let _ = Reflect::set(&object, &(*name).into(), value);
    }
    object.into()
}
