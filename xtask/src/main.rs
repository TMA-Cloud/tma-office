//! Developer tasks:
//!
//! - `cargo xtask ci`: format, lint and test everything, and check the release notes.
//! - `cargo xtask check [part ...]`: lint and test all parts or those named: shared, word, excel, powerpoint, pdf.
//! - `cargo xtask fmt [--check]`: rustfmt for Rust, Prettier for the rest.
//! - `cargo xtask changelog`: check the release notes in `changelog/`.
//! - `cargo xtask data`: download the fonts, dictionaries and reading models listed in `downloads.tsv`.
//! - `cargo xtask pages [--release] [part ...]`: build the pages into `dist/`, as the server serves them.
//!   For a release, the fonts and dictionaries are the part `shared`.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod changelog;
mod data;
mod pages;
mod workspaces;

use std::process::{Command, ExitCode};

use workspaces::Workspace;

/// Pinned, so every machine and CI format the same way.
const PRETTIER: &str = "prettier@3.10.1";

type Outcome = Result<(), String>;

fn run(command: &mut Command) -> Outcome {
    let words: Vec<_> =
        std::iter::once(command.get_program()).chain(command.get_args()).map(|w| w.to_string_lossy()).collect();
    let words = words.join(" ");
    println!("$ {words}");
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{words}: {status}")),
        Err(e) => Err(format!("{words}: {e}")),
    }
}

fn fmt(check: bool) -> Outcome {
    for workspace in &workspaces::ALL {
        workspace.fmt(check)?;
    }
    let npx = if cfg!(windows) { "npx.cmd" } else { "npx" };
    let mode = if check { "--check" } else { "--write" };
    run(Command::new(npx).args(["--yes", PRETTIER, mode, "--log-level", "warn", "."]))
}

fn check(parts: &[&str]) -> Outcome {
    data::fetch()?;
    workspaces::named(parts)?.into_iter().try_for_each(Workspace::check)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["ci"] => fmt(true).and_then(|()| changelog::check()).and_then(|()| check(&[])),
        ["check", parts @ ..] => check(parts),
        ["fmt"] => fmt(false),
        ["fmt", "--check"] => fmt(true),
        ["changelog"] => changelog::check(),
        ["data"] => data::fetch(),
        ["pages", "--release", parts @ ..] => pages::build(true, parts),
        ["pages", parts @ ..] => pages::build(false, parts),
        _ => {
            Err("usage: cargo xtask <ci | check [part ...] | fmt [--check] | changelog | data | pages [--release] [part ...]>"
                .into())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
