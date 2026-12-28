//! Fonts, dictionaries and reading models: downloaded once into `target/data/`, each checked against its SHA-256.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use sha2::Digest as _;

use crate::Outcome;

const LIST: &str = include_str!("../downloads.tsv");
pub const FOLDER: &str = "target/data";

/// GitHub refuses many requests at once, so what is still missing is asked for again after a while.
const ROUNDS: u64 = 8;

struct Download {
    file: PathBuf,
    sha256: &'static str,
    url: &'static str,
}

fn listed() -> Result<Vec<Download>, String> {
    let mut files = Vec::new();
    for line in LIST.lines().filter(|line| !line.starts_with('#')) {
        let [file, sha256, url] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(format!("downloads.tsv: not three columns: {line}"));
        };
        files.push(Download { file: Path::new(FOLDER).join(file), sha256, url });
    }
    Ok(files)
}

/// Copies the listed files of one folder. An older list may have left others there.
pub fn copy(folder: &str, to: &Path) -> Outcome {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let from = Path::new(FOLDER).join(folder);
    for file in listed()?.into_iter().map(|d| d.file).filter(|file| file.parent() == Some(&from)) {
        let name = file.file_name().unwrap_or_default();
        std::fs::copy(&file, to.join(name)).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(())
}

pub fn fetch() -> Outcome {
    let mut missing = listed()?;
    missing.retain(|d| !matches(&d.file, d.sha256));
    for round in 0..ROUNDS {
        if missing.is_empty() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(15 * round));
        println!("Downloading {} files into {FOLDER}/", missing.len());
        download(&missing)?;
        for d in &missing {
            if matches(&partial(&d.file), d.sha256) {
                std::fs::rename(partial(&d.file), &d.file).map_err(|e| format!("{}: {e}", d.file.display()))?;
            }
        }
        missing.retain(|d| !matches(&d.file, d.sha256));
    }
    match missing.first() {
        Some(d) => Err(format!("{} can't be had, or is not the file downloads.tsv lists", d.url)),
        None => Ok(()),
    }
}

/// One curl for all of them, so they share connections. What it couldn't get stays missing.
fn download(files: &[Download]) -> Outcome {
    let mut curl = Command::new("curl");
    curl.args(["--fail", "--silent", "--show-error", "--location", "--create-dirs", "--max-time", "300"]);
    curl.args(["--parallel", "--parallel-max", "6"]);
    for d in files {
        curl.arg("--output").arg(partial(&d.file)).arg(d.url);
    }
    curl.status().map(|_| ()).map_err(|e| format!("curl: {e}"))
}

fn partial(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

fn matches(file: &Path, sha256: &str) -> bool {
    std::fs::read(file).is_ok_and(|bytes| {
        let found: String = sha2::Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        found == sha256
    })
}
