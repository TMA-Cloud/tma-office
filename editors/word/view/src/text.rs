//! The words of each page as real, invisible text over the drawn one, so the browser's own
//! selecting, copying and finding work, on a phone and in a screen reader too.

use std::fmt::Write as _;

use tma_host::page::{document, listen};
use wasm_bindgen::prelude::*;
use web_sys::{CanvasRenderingContext2d, Element, HtmlCanvasElement};
use wordcraft_doc::PartKind;
use wordcraft_doc::props::TextDirection;
use wordcraft_doc::{Document, StoryRef};
use wordcraft_layout::para::{ClKind, VisCl};
use wordcraft_layout::{Page, ParaLayout, Placed};

use crate::words::{joined, shown};

/// What the widths are measured at, as large as the drawn text is small.
const MEASURED: f64 = 100.0;

/// Measures text in the font the page's hidden text has.
pub struct Ruler(CanvasRenderingContext2d);

impl Ruler {
    pub fn new() -> Result<Self, JsValue> {
        let canvas: HtmlCanvasElement = document().ok_or("no page")?.create_element("canvas")?.unchecked_into();
        let context: CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no 2d canvas")?.unchecked_into();
        context.set_font(&format!("{MEASURED}px sans-serif"));
        Ok(Self(context))
    }

    /// The width of `text` in a font one unit high.
    fn width(&self, text: &str) -> f64 {
        self.0.measure_text(text).map_or(0.0, |m| m.width() / MEASURED)
    }
}

/// The page's text as HTML: a paragraph each, its lines placed in points from the page's corner.
pub fn html(doc: &Document, page: &Page, ruler: &Ruler) -> String {
    let mut html = String::new();
    add(doc, &page.items, ruler, &mut html);
    html
}

fn add(doc: &Document, items: &[Placed], ruler: &Ruler, html: &mut String) {
    for item in items {
        match item {
            Placed::Lines { story, path, para, l0, l1, x, y, turn } => {
                let Some(text) = doc.para(*story, path).map(|p| p.text.as_str()) else { continue };
                let repeated = match story {
                    StoryRef::Body => false,
                    StoryRef::Part(id) => {
                        doc.parts.get(id).is_some_and(|p| matches!(p.kind, PartKind::Header | PartKind::Footer))
                    }
                };
                html.push_str(if repeated { "<p class=\"repeated\"" } else { "<p" });
                // Only a part of its paragraph, whose other parts are on other pages.
                if *l0 > 0 || *l1 < para.lines.len() {
                    let _ = write!(html, " data-of=\"{story:?} {:?}\"", path.0);
                }
                html.push('>');
                for line in *l0..*l1 {
                    add_line(para, line, *l0, text, (*x, *y, *turn), ruler, html);
                }
                html.push_str("</p>");
            }
            Placed::Clip { items, .. } => add(doc, items, ruler, html),
            _ => {}
        }
    }
}

/// A stretch of a line in one style and direction, which one box can hold.
#[derive(Default)]
struct Piece {
    text: String,
    left: f32,
    right: f32,
    look: (u32, bool),
}

fn add_line(
    para: &ParaLayout,
    line: usize,
    first: usize,
    text: &str,
    (x, y, turn): (f32, f32, TextDirection),
    ruler: &Ruler,
    html: &mut String,
) {
    let (Some(l), Some(top)) = (para.lines.get(line), para.lines.get(first)) else { return };
    let size = f64::from((l.text_asc + l.text_desc).max(1.0));
    let above = l.baseline - top.top - l.text_asc;
    let put = |piece: Piece, html: &mut String| {
        let natural = ruler.width(&piece.text);
        if natural <= 0.0 || piece.right <= piece.left {
            return;
        }
        let (px, py, degrees) = match turn {
            TextDirection::Horizontal => (x + piece.left, y + above, 0),
            TextDirection::Down => (x - above, y + piece.left, 90),
            TextDirection::Up => (x + above, y - piece.left, -90),
        };
        let stretch = f64::from(piece.right - piece.left) / (natural * size);
        let _ = write!(html, "<span style=\"--x:{px:.2};--y:{py:.2};--h:{size:.2};--w:{stretch:.4}");
        if degrees != 0 {
            let _ = write!(html, ";--turn:{degrees}deg");
        }
        html.push_str(if piece.look.1 { "\" dir=\"rtl\">" } else { "\">" });
        escape(&piece.text, html);
        html.push_str("</span>");
    };
    let mut piece = Piece::default();
    for k in l.c0..l.c1 {
        let (Some(cluster), Some(left), Some(right)) = (para.clusters.get(k), l.cl_left(k), l.cl_right(k)) else {
            continue;
        };
        let gap = match cluster.kind {
            // Hidden text is a marker too, and stays hidden here.
            ClKind::Marker => continue,
            ClKind::Text | ClKind::Space => None,
            ClKind::Tab => Some("<i>\t</i>"),
            ClKind::LineBreak => Some("<i>\n</i>"),
            _ => Some(""),
        };
        let (shown, is_object) = shown(para, k, text);
        let gap = gap.filter(|_| !is_object);
        let look = (cluster.style, l.vis.get(k - l.c0).is_some_and(VisCl::is_rtl));
        if (gap.is_some() || look != piece.look) && !piece.text.is_empty() {
            put(std::mem::take(&mut piece), html);
        }
        if let Some(gap) = gap {
            html.push_str(gap);
            continue;
        }
        if piece.text.is_empty() {
            piece = Piece { text: String::new(), left, right, look };
        }
        piece.left = piece.left.min(left);
        piece.right = piece.right.max(right);
        piece.text.extend(shown.chars().filter(|c| *c != '\u{fffc}'));
    }
    put(piece, html);
}

fn escape(text: &str, html: &mut String) {
    for c in text.chars() {
        match c {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            c if c.is_control() => html.push(' '),
            c => html.push(c),
        }
    }
}

/// Copies paragraphs as paragraphs: the browser would end a line wherever the page does.
pub fn copy_paragraphs(pages: &Element) {
    listen(pages, "copy", |event| {
        if let Some(text) = selected()
            && let Some(clipboard) = event.unchecked_ref::<web_sys::ClipboardEvent>().clipboard_data()
            && clipboard.set_data("text/plain", &text).is_ok()
        {
            event.prevent_default();
        }
    });
}

/// The selected text; `None` when it lies in one line, which the browser copies well itself.
fn selected() -> Option<String> {
    let part = web_sys::window()?.get_selection().ok()??.get_range_at(0).ok()?.clone_contents().ok()?;
    let paragraphs = part.query_selector_all("p:not(.repeated)").ok()?;
    let paragraphs = (0..paragraphs.length()).filter_map(|i| paragraphs.item(i));
    let text = joined(paragraphs.map(|paragraph| {
        let paragraph: Element = paragraph.unchecked_into();
        (paragraph.get_attribute("data-of"), paragraph.text_content().unwrap_or_default())
    }));
    if text.is_empty() { part.text_content().filter(|t| !t.is_empty()) } else { Some(text) }
}
