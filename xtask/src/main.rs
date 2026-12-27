//! Developer tasks:
//!
//! - `cargo xtask ci`: everything CI checks.
//! - `cargo xtask fmt [--check]`: rustfmt for Rust, Prettier for the rest.
//! - `cargo xtask data`: download the fonts and dictionaries listed in `downloads.tsv`.
//! - `cargo xtask pages [--release]`: build the pages into `dist/`, as the server serves them.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod data;
mod pages;

use std::process::{Command, ExitCode};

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

fn cargo(args: &str) -> Outcome {
    run(Command::new("cargo").args(args.split(' ')))
}

fn fmt(check: bool) -> Outcome {
    cargo(if check { "fmt --all --check" } else { "fmt --all" })?;
    let npx = if cfg!(windows) { "npx.cmd" } else { "npx" };
    let mode = if check { "--check" } else { "--write" };
    run(Command::new(npx).args(["--yes", PRETTIER, mode, "--log-level", "warn", "."]))
}

/// The pages are browser code, so Clippy reads the workspace twice: for this system and for the web.
fn ci() -> Outcome {
    fmt(true)?;
    data::fetch()?;
    cargo("clippy --workspace --all-targets --locked -- -D warnings")?;
    cargo(
        "clippy --workspace --exclude xtask --exclude tma-office --target wasm32-unknown-unknown --locked -- -D warnings",
    )?;
    cargo("test --workspace --locked")
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["ci"] => ci(),
        ["fmt"] => fmt(false),
        ["fmt", "--check"] => fmt(true),
        ["data"] => data::fetch(),
        ["pages"] => pages::build(false),
        ["pages", "--release"] => pages::build(true),
        _ => Err("usage: cargo xtask <ci | fmt [--check] | data | pages [--release]>".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
