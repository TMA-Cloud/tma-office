//! `dist/`, laid out as the server serves it: `office/word/edit/`, `office/fonts/` and so on.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use crate::{Outcome, data, run};

const DIST: &str = "dist/office";
const PAGES: [&str; 2] = ["apps/word-view", "apps/word-edit"];
/// What gets a packed copy beside it. Browsers ask for brotli only over https, so gzip is there too.
const PACKED: [&str; 7] = ["wasm", "js", "css", "html", "ttf", "aff", "dic"];

/// A release build is less than half the size but takes several times longer, and packs every file.
pub fn build(release: bool) -> Outcome {
    data::fetch()?;
    for page in PAGES {
        let mut trunk = Command::new("trunk");
        trunk.args(["build", "--locked", "--cargo-profile", "web"]);
        // Only then does trunk run wasm-opt.
        if release {
            trunk.arg("--release");
        }
        run(trunk.current_dir(page).env_remove("NO_COLOR"))?;
    }
    for folder in ["fonts", "dictionaries"] {
        copy(&Path::new(data::FOLDER).join(folder), &Path::new(DIST).join(folder))
            .map_err(|e| format!("{folder}: {e}"))?;
    }
    if release { pack() } else { Ok(()) }
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        std::fs::copy(entry.path(), to.join(entry.file_name()))?;
    }
    Ok(())
}

fn pack() -> Outcome {
    let mut files = Vec::new();
    find(Path::new(DIST), &mut files).map_err(|e| format!("{DIST}: {e}"))?;
    // Largest first, so the longest job doesn't start last.
    files.sort_by_key(|file| std::fs::metadata(file).map(|m| m.len()).unwrap_or_default());
    println!("Packing {} files", files.len());
    let queue = Mutex::new(files);
    let next = || queue.lock().ok()?.pop();
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    std::thread::scope(|scope| {
        let work = || {
            while let Some(file) = next() {
                pack_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            }
            Ok(())
        };
        let running: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
        running.into_iter().try_for_each(|worker| worker.join().map_err(|_| "packing stopped".to_owned())?)
    })
}

fn find(folder: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            find(&path, files)?;
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| PACKED.contains(&e)) {
            files.push(path);
        }
    }
    Ok(())
}

fn pack_file(file: &Path) -> std::io::Result<()> {
    let bytes = std::fs::read(file)?;
    let beside = |extension: &str| {
        let mut name = file.as_os_str().to_owned();
        name.push(extension);
        PathBuf::from(name)
    };
    let mut brotli = Vec::new();
    let settings =
        brotli::enc::BrotliEncoderParams { quality: 11, lgwin: 24, size_hint: bytes.len(), ..Default::default() };
    brotli::BrotliCompress(&mut bytes.as_slice(), &mut brotli, &settings)?;
    std::fs::write(beside(".br"), brotli)?;
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    gzip.write_all(&bytes)?;
    std::fs::write(beside(".gz"), gzip.finish()?)
}
