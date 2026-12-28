//! The pages: laid out once, drawn as they come near the screen and let go again after.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use tma_host::page::{after, document, listen, on_window};
use wasm_bindgen::prelude::*;
use web_sys::{
    CanvasRenderingContext2d, Element, HtmlCanvasElement, HtmlElement, ImageData, IntersectionObserver,
    IntersectionObserverEntry,
};
use wordcraft_doc::Document;
use wordcraft_layout::DocLayout;

use crate::search::Search;
use crate::start::element;
use crate::text::{self, Ruler};

/// CSS pixels in a point at 100%.
const PX_PER_PT: f64 = 96.0 / 72.0;
const MIN_ZOOM: f64 = 0.25;
const MAX_ZOOM: f64 = 4.0;
const STEP: f64 = 1.25;
/// The longest canvas side drawn; phones refuse much larger ones.
const MAX_SIDE: f64 = 4096.0;

pub struct Viewer {
    doc: Document,
    layout: DocLayout,
    scroller: HtmlElement,
    /// One frame per page, sized before anything is drawn so scrolling never jumps.
    frames: Vec<HtmlElement>,
    near: RefCell<Vec<bool>>,
    zoom: Cell<f64>,
    /// Follows the window's width until the person picks a zoom.
    fit: Cell<bool>,
    /// What [`density`] was when the pages were last drawn.
    density: Cell<f64>,
}

/// The screen's pixels in a CSS pixel.
fn density() -> f64 {
    web_sys::window().map_or(1.0, |w| w.device_pixel_ratio())
}

impl Viewer {
    pub fn start(doc: Document) -> Result<(), JsValue> {
        let layout = wordcraft_layout::layout(&doc, &mut Default::default(), &Default::default());
        let page = document().ok_or("no page")?;
        let scroller = element("pages").ok_or("no place for the pages")?;
        let total = layout.pages.len();
        let mut frames = Vec::with_capacity(total);
        for i in 0..total {
            let frame = page.create_element("div")?;
            frame.set_class_name("page");
            frame.set_attribute("role", "group")?;
            frame.set_attribute("aria-label", &format!("Page {} of {total}", i + 1))?;
            frame.set_attribute("data-page", &i.to_string())?;
            // The drawing, what the search found on it, then the text over both.
            frame.set_inner_html(
                "<div></div><div class=\"marks\" aria-hidden=\"true\"></div><div class=\"text\"></div>",
            );
            scroller.append_child(&frame)?;
            frames.push(frame.unchecked_into());
        }
        let near = RefCell::new(vec![false; total]);
        let (zoom, fit, density) = (Cell::new(1.0), Cell::new(true), Cell::new(density()));
        let viewer = Rc::new(Self { doc, layout, scroller, frames, near, zoom, fit, density });
        viewer.fit_width();
        viewer.watch()?;
        viewer.connect();
        viewer.say_place();
        text::copy_paragraphs(&viewer.scroller);
        viewer.add_text(Rc::new(Ruler::new()?), 0);
        Search::start(viewer);
        Ok(())
    }

    pub fn document(&self) -> (&Document, &DocLayout) {
        (&self.doc, &self.layout)
    }

    pub fn count(&self) -> usize {
        self.frames.len()
    }

    pub fn focus(&self) {
        let _ = self.scroller.focus();
    }

    /// Puts the search's marks, as HTML for each page, in place of the last ones.
    pub fn mark(&self, pages: &[String]) {
        for (frame, html) in self.frames.iter().zip(pages) {
            if let Some(marks) = frame.children().item(1).filter(|m| !html.is_empty() || m.child_element_count() > 0) {
                marks.set_inner_html(html);
            }
        }
    }

    /// Shows a place `y` points down a page, unless it is on the screen already.
    pub fn scroll_to(&self, page: usize, y: f32) {
        let Some(frame) = self.frames.get(page) else { return };
        let top =
            f64::from(frame.offset_top() - self.scroller.offset_top()) + f64::from(y) * PX_PER_PT * self.zoom.get();
        let (seen, height) = (f64::from(self.scroller.scroll_top()), f64::from(self.scroller.client_height()));
        if top < seen + 16.0 || top > seen + height - 48.0 {
            self.scroller.set_scroll_top((top - height / 3.0) as i32);
        }
    }

    /// Lays the text over a few pages at a time, so a long document doesn't hold up the page.
    fn add_text(self: &Rc<Self>, ruler: Rc<Ruler>, from: usize) {
        const AT_ONCE: usize = 8;
        let pages = self.frames.iter().zip(&self.layout.pages).skip(from).take(AT_ONCE);
        for (frame, page) in pages {
            if let Some(over) = frame.last_element_child() {
                over.set_inner_html(&text::html(&self.doc, page, &ruler));
            }
        }
        if from + AT_ONCE < self.frames.len() {
            let viewer = self.clone();
            after(0, move || viewer.add_text(ruler, from + AT_ONCE));
        }
    }

    fn fit_width(&self) {
        let widest = self.layout.pages.iter().map(|p| f64::from(p.w)).fold(1.0, f64::max) * PX_PER_PT;
        let room = f64::from(self.scroller.client_width()) - 32.0;
        self.set_zoom((room / widest).min(1.0));
    }

    fn set_zoom(&self, zoom: f64) {
        let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let (top, height) = (f64::from(self.scroller.scroll_top()), f64::from(self.scroller.scroll_height()));
        self.zoom.set(zoom);
        for (frame, page) in self.frames.iter().zip(&self.layout.pages) {
            let (w, h) = (f64::from(page.w) * PX_PER_PT * zoom, f64::from(page.h) * PX_PER_PT * zoom);
            let _ =
                frame.set_attribute("style", &format!("width:{w:.2}px;height:{h:.2}px;--pt:{:.4}px", PX_PER_PT * zoom));
        }
        // The same place in the document stays at the top.
        self.scroller.set_scroll_top((top / height.max(1.0) * f64::from(self.scroller.scroll_height())).round() as i32);
        if let Some(level) = element("level") {
            let percent = format!("{:.0}%", zoom * 100.0);
            let _ = level.set_attribute("aria-label", &format!("{percent}, fit the page width"));
            level.set_text_content(Some(&percent));
        }
        self.draw_near();
    }

    fn draw_near(&self) {
        self.density.set(density());
        for i in 0..self.frames.len() {
            if self.near.borrow()[i] {
                self.draw(i);
            }
        }
    }

    fn draw(&self, i: usize) {
        if let Err(e) = self.try_draw(i) {
            log::error!("page {} couldn't be drawn: {e:?}", i + 1);
        }
    }

    fn try_draw(&self, i: usize) -> Result<(), JsValue> {
        let page = &self.layout.pages[i];
        let longest = f64::from(page.w.max(page.h)).max(1.0);
        let scale = (PX_PER_PT * self.zoom.get() * density()).min(MAX_SIDE / longest);
        let drawn = wordcraft_render::render_page(&self.doc, page, scale as f32, &Default::default());
        let canvas: HtmlCanvasElement = document().ok_or("no page")?.create_element("canvas")?.unchecked_into();
        canvas.set_width(drawn.width);
        canvas.set_height(drawn.height);
        let context: CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no 2d canvas")?.unchecked_into();
        let pixels = drawn.to_straight();
        let image =
            ImageData::new_with_u8_clamped_array_and_sh(wasm_bindgen::Clamped(&pixels), drawn.width, drawn.height)?;
        context.put_image_data(&image, 0.0, 0.0)?;
        if let Some(drawing) = self.frames[i].first_element_child() {
            drawing.replace_children_with_node_1(&canvas);
        }
        Ok(())
    }

    /// Draws pages within a screen of the view and frees the others.
    fn watch(self: &Rc<Self>) -> Result<(), JsValue> {
        let viewer = self.clone();
        let changed = Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
            for entry in entries.iter() {
                let entry: IntersectionObserverEntry = entry.unchecked_into();
                let Some(i) = entry.target().get_attribute("data-page").and_then(|n| n.parse::<usize>().ok()) else {
                    continue;
                };
                let near = entry.is_intersecting();
                viewer.near.borrow_mut()[i] = near;
                if near {
                    viewer.draw(i);
                } else {
                    if let Some(drawing) = viewer.frames[i].first_element_child() {
                        drawing.replace_children_with_node_0();
                    }
                }
            }
        });
        let options = web_sys::IntersectionObserverInit::new();
        options.set_root(Some(self.scroller.unchecked_ref::<Element>()));
        options.set_root_margin("100% 0px");
        let observer = IntersectionObserver::new_with_options(changed.as_ref().unchecked_ref(), &options)?;
        changed.forget();
        for frame in &self.frames {
            observer.observe(frame);
        }
        Ok(())
    }

    fn pick_zoom(&self, zoom: f64) {
        self.fit.set(false);
        self.set_zoom(zoom);
    }

    fn connect(self: &Rc<Self>) {
        let on = |id: &str, run: fn(&Self)| {
            if let Some(button) = element(id) {
                let viewer = self.clone();
                listen(&button, "click", move |_| run(&viewer));
            }
        };
        on("out", |v| v.pick_zoom(v.zoom.get() / STEP));
        on("in", |v| v.pick_zoom(v.zoom.get() * STEP));
        on("level", |v| {
            v.fit.set(true);
            v.fit_width();
        });
        let viewer = self.clone();
        listen(&self.scroller, "scroll", move |_| viewer.say_place());
        let viewer = self.clone();
        on_window("resize", move |_| {
            if viewer.fit.get() {
                viewer.fit_width();
            } else if viewer.density.get() != density() {
                viewer.draw_near();
            }
        });
        self.follow_density();
        self.focus();
    }

    /// Draws again on a screen of another kind, where the window may keep its size. The browser tells only that
    /// the density is no longer the one asked about, so each change asks anew.
    fn follow_density(self: &Rc<Self>) {
        let same = format!("(resolution: {}dppx)", density());
        let Some(query) = web_sys::window().and_then(|w| w.match_media(&same).ok().flatten()) else { return };
        let viewer = self.clone();
        let changed = Closure::once_into_js(move || {
            viewer.draw_near();
            viewer.follow_density();
        });
        query.set_onchange(Some(changed.unchecked_ref()));
    }

    /// The page across the middle of the screen.
    pub fn page_in_view(&self) -> usize {
        let middle = self.scroller.scroll_top() + self.scroller.client_height() / 2;
        let top = self.scroller.offset_top();
        self.frames.iter().rposition(|f| f.offset_top() - top <= middle).unwrap_or(0)
    }

    /// Says that page as "2 of 5".
    fn say_place(&self) {
        let i = self.page_in_view();
        if let Some(place) = element("place") {
            place.set_text_content(Some(&format!("{} of {}", i + 1, self.frames.len())));
        }
    }
}
