//! What PdfCraft saves, on its way to TMA Cloud.

use std::cell::{Cell, RefCell};

use tma_host::plan::{OpenNames, Whose};
use tma_host::store::{self, Offer, Reply};

#[derive(Default)]
pub struct Saves {
    /// The name of TMA Cloud's file.
    name: RefCell<String>,
    open: RefCell<OpenNames>,
    /// Passes for which a save may still be the answer to "Save changes before closing?", which is about any
    /// document, not the one in front.
    closing: Cell<u8>,
    tickets: Cell<u64>,
    /// The save TMA Cloud hasn't answered yet.
    sent: Cell<Option<u64>>,
}

impl Saves {
    /// `asking` while the question is open, `quiet` when no dialog is: another may follow it before the save.
    pub fn set_closing(&self, asking: bool, quiet: bool) {
        if asking {
            self.closing.set(4);
        } else if quiet {
            self.closing.set(self.closing.get().saturating_sub(1));
        }
    }

    pub fn set_open(&self, name: String, mut open: OpenNames) {
        if self.closing.get() > 0 {
            open.in_front = None;
        }
        self.name.replace(name);
        self.open.replace(open);
    }

    /// Takes a save; PdfCraft shows an `Err` and keeps the document open.
    pub fn take(&self, called: &str, bytes: &[u8], save_as: bool) -> Result<(), String> {
        let whose = self.open.borrow().whose(called);
        if whose == Whose::Unclear {
            return Err("Two open PDFs have this name. Bring it to the front and save it before you close it.".into());
        }
        let ticket = self.tickets.get() + 1;
        self.tickets.set(ticket);
        let ours = whose == Whose::Ours;
        let name = if ours && !save_as { self.name.borrow().clone() } else { called.to_owned() };
        let offer = Offer::new(ticket, name, bytes.to_vec(), save_as);
        if ours {
            self.sent.set(Some(ticket));
            store::offer(offer);
        } else {
            store::download_other(offer);
            store::take_reply(ticket);
        }
        Ok(())
    }

    /// What became of the save of TMA Cloud's PDF, once.
    pub fn reply(&self) -> Option<Reply> {
        let reply = store::take_reply(self.sent.get()?)?;
        self.sent.set(None);
        Some(reply)
    }
}
