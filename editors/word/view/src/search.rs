//! The search bar: marks every match on the pages and steps from one to the next.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::rc::Rc;

use tma_host::page::{listen, on_window};
use wasm_bindgen::prelude::*;
use web_sys::{HtmlInputElement, KeyboardEvent};
use wordcraft_doc::{Path, Pos, StoryRef};
use wordcraft_layout::Placed;

use crate::find::places;
use crate::pages::Viewer;
use crate::start::element;
use crate::words::Words;

/// More marks than this would say nothing and slow the pages down.
const MOST: usize = 2000;

/// The boxes a match covers: page, left, top, width and height in points.
type Marks = Vec<(usize, [f32; 4])>;

pub struct Search {
    viewer: Rc<Viewer>,
    input: HtmlInputElement,
    /// Every paragraph on the pages once, as they show it; read when something is first looked for.
    words: OnceCell<Vec<(StoryRef, Path, Words)>>,
    found: RefCell<Vec<Marks>>,
    /// Whether there were more than [`MOST`].
    more: Cell<bool>,
    at: Cell<usize>,
}

impl Search {
    pub fn start(viewer: Rc<Viewer>) {
        let Some(input) = element("words") else { return };
        let input: HtmlInputElement = input.unchecked_into();
        let search = Rc::new(Self {
            viewer,
            input,
            words: OnceCell::new(),
            found: RefCell::default(),
            more: Cell::new(false),
            at: Cell::new(0),
        });
        let on = |id: &str, run: fn(&Self)| {
            if let Some(button) = element(id) {
                let search = search.clone();
                listen(&button, "click", move |_| run(&search));
            }
        };
        on("find", Self::open);
        on("before", |s| s.step(false));
        on("after", |s| s.step(true));
        on("close", Self::close);
        let typed = search.clone();
        listen(&search.input, "input", move |_| typed.look());
        on_window("keydown", move |event| search.key(event.unchecked_ref()));
    }

    fn key(&self, event: &KeyboardEvent) {
        let (open, typing) = (self.is_open(), self.is_typing());
        let find = (event.ctrl_key() || event.meta_key()) && !event.alt_key() && event.key().eq_ignore_ascii_case("f");
        match event.key().as_str() {
            // A second Ctrl+F opens the browser's own search.
            _ if find && !typing => self.open(),
            "F3" if open => self.step(!event.shift_key()),
            "Enter" if typing => self.step(!event.shift_key()),
            "Escape" if open => self.close(),
            _ => return,
        }
        event.prevent_default();
    }

    fn is_open(&self) -> bool {
        element("search").is_some_and(|bar| !bar.hidden())
    }

    fn is_typing(&self) -> bool {
        tma_host::page::document().and_then(|d| d.active_element()).is_some_and(|e| e.id() == "words")
    }

    fn open(&self) {
        if let Some(bar) = element("search") {
            bar.set_hidden(false);
        }
        let _ = self.input.focus();
        self.input.select();
        self.look();
    }

    fn close(&self) {
        if let Some(bar) = element("search") {
            bar.set_hidden(true);
        }
        self.found.borrow_mut().clear();
        self.show();
        self.viewer.focus();
    }

    /// Finds the words anew and goes to the first match from the top of the screen on.
    fn look(&self) {
        let mut found = self.matches(&self.input.value());
        found.sort_by(|a, b| match (a.first(), b.first()) {
            (Some((p, a)), Some((q, b))) => p.cmp(q).then(a[1].total_cmp(&b[1])).then(a[0].total_cmp(&b[0])),
            _ => std::cmp::Ordering::Equal,
        });
        let here = self.viewer.page_in_view();
        self.at.set(found.iter().position(|m| m.first().is_some_and(|(page, _)| *page >= here)).unwrap_or(0));
        *self.found.borrow_mut() = found;
        self.show();
        self.go();
    }

    fn words(&self) -> Vec<(StoryRef, Path, Words)> {
        let (doc, layout) = self.viewer.document();
        let mut words = Vec::new();
        let mut seen = BTreeSet::new();
        let pages = layout.pages.iter();
        let mut items: Vec<&Placed> = pages.flat_map(|p| [&p.header, &p.items, &p.footer]).flatten().rev().collect();
        while let Some(item) = items.pop() {
            match item {
                Placed::Clip { items: inside, .. } => items.extend(inside.iter().rev()),
                Placed::Lines { story, path, para, .. } if seen.insert((*story, path)) => {
                    if let Some(paragraph) = doc.para(*story, path) {
                        words.push((*story, path.clone(), Words::of(para, &paragraph.text)));
                    }
                }
                _ => {}
            }
        }
        words
    }

    fn matches(&self, wanted: &str) -> Vec<Marks> {
        let (doc, layout) = self.viewer.document();
        let mut found = Vec::new();
        self.more.set(false);
        for (story, path, words) in self.words.get_or_init(|| self.words()) {
            for place in places(&words.text, wanted).iter().map(|place| words.place(place)) {
                if found.len() == MOST {
                    self.more.set(true);
                    return found;
                }
                let end = |off| Pos::new(*story, path.clone(), off);
                let marks: Marks = layout
                    .selection_rects(doc, &end(place.start), &end(place.end), 0)
                    .into_iter()
                    .map(|(page, r)| (page, [r.x, r.y, r.w, r.h]))
                    .collect();
                if !marks.is_empty() {
                    found.push(marks);
                }
            }
        }
        found
    }

    fn step(&self, on: bool) {
        let total = self.found.borrow().len();
        if total > 0 {
            self.at.set((self.at.get() + if on { 1 } else { total - 1 }) % total);
            self.show();
            self.go();
        }
    }

    fn go(&self) {
        if let Some((page, place)) = self.found.borrow().get(self.at.get()).and_then(|m| m.first()) {
            self.viewer.scroll_to(*page, place[1]);
        }
    }

    fn show(&self) {
        let found = self.found.borrow();
        let mut pages: Vec<String> = vec![String::new(); self.viewer.count()];
        for (i, marks) in found.iter().enumerate() {
            for (page, [x, y, w, h]) in marks {
                let now = if i == self.at.get() { " class=\"now\"" } else { "" };
                if let Some(html) = pages.get_mut(*page) {
                    let _ = write!(html, "<b{now} style=\"--x:{x:.2};--y:{y:.2};--w:{w:.2};--h:{h:.2}\"></b>");
                }
            }
        }
        self.viewer.mark(&pages);
        let words = match found.len() {
            _ if self.input.value().trim().is_empty() => String::new(),
            0 => "Not found".into(),
            total => format!("{} of {total}{}", self.at.get() + 1, if self.more.get() { "+" } else { "" }),
        };
        if let Some(count) = element("count") {
            count.set_text_content(Some(&words));
        }
        for id in ["before", "after"] {
            if let Some(button) = element(id) {
                button.unchecked_into::<web_sys::HtmlButtonElement>().set_disabled(found.is_empty());
            }
        }
    }
}
