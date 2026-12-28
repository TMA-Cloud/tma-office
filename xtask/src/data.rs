//! Fonts, dictionaries and reading models: downloaded once into `target/data/`, each checked against its SHA-256.

use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::Digest as _;

use crate::Outcome;

const LIST: &str = include_str!("../downloads.tsv");
pub const FOLDER: &str = "target/data";

pub fn fetch() -> Outcome {
    let mut missing = Vec::new();
    for line in LIST.lines().filter(|line| !line.starts_with('#')) {
        let [file, sha256, url] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(format!("downloads.tsv: not three columns: {line}"));
        };
        let file = Path::new(FOLDER).join(file);
        if !matches(&file, sha256) {
            missing.push((file, sha256, url));
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    println!("Downloading {} files into {FOLDER}/", missing.len());
    // One curl for all of them, so they share connections.
    let mut curl = Command::new("curl");
    curl.args(["--fail", "--silent", "--show-error", "--location", "--parallel", "--create-dirs"]);
    // GitHub refuses a burst of requests, and may ask to come back much later than a build can wait.
    curl.args(["--parallel-max", "8", "--retry", "6", "--retry-max-time", "180", "--max-time", "300"]);
    for (file, _, url) in &missing {
        curl.arg("--output").arg(partial(file)).arg(url);
    }
    if !curl.status().map_err(|e| format!("curl: {e}"))?.success() {
        return Err("curl could not download every file".into());
    }
    for (file, sha256, url) in &missing {
        if !matches(&partial(file), sha256) {
            return Err(format!("{url} is not the file downloads.tsv lists"));
        }
        std::fs::rename(partial(file), file).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(())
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
