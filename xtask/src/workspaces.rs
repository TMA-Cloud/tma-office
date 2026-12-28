//! The Cargo workspaces of this repository: the shared one, and one for each editor.

use std::process::Command;

use crate::{Outcome, run};

pub struct Workspace {
    /// What the commands call it.
    pub name: &'static str,
    pub folder: &'static str,
    /// Its pages, below `folder`.
    pub pages: &'static [&'static str],
    /// Packages that never run in a browser.
    native: &'static [&'static str],
}

pub const ALL: [Workspace; 5] = [
    Workspace { name: "shared", folder: ".", pages: &[], native: &["xtask", "tma-office"] },
    Workspace { name: "word", folder: "editors/word", pages: &["view", "edit"], native: &[] },
    Workspace { name: "excel", folder: "editors/excel", pages: &["page"], native: &[] },
    Workspace { name: "powerpoint", folder: "editors/powerpoint", pages: &["page"], native: &[] },
    Workspace { name: "pdf", folder: "editors/pdf", pages: &["page"], native: &[] },
];

/// The workspaces `names` asks for; all of them when it names none.
pub fn named(names: &[&str]) -> Result<Vec<&'static Workspace>, String> {
    if names.is_empty() {
        return Ok(ALL.iter().collect());
    }
    let find = |name: &&str| ALL.iter().find(|w| w.name == *name).ok_or_else(|| format!("no part is called {name}"));
    names.iter().map(find).collect()
}

impl Workspace {
    fn cargo(&self, args: &str) -> Outcome {
        run(Command::new("cargo").args(args.split_whitespace()).current_dir(self.folder))
    }

    pub fn fmt(&self, check: bool) -> Outcome {
        self.cargo(if check { "fmt --all --check" } else { "fmt --all" })
    }

    /// The pages are browser code, so Clippy reads each workspace twice: for this system and for the web.
    pub fn check(&self) -> Outcome {
        self.cargo("clippy --workspace --all-targets --locked -- -D warnings")?;
        let native: String = self.native.iter().map(|package| format!("--exclude {package} ")).collect();
        self.cargo(&format!("clippy --workspace {native} --target wasm32-unknown-unknown --locked -- -D warnings"))?;
        self.cargo("test --workspace --locked")
    }
}
