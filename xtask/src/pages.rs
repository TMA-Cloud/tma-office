//! `dist/`, laid out as the server serves it: `office/word/edit/`, `office/fonts/` and so on.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use crate::{Outcome, data, run, workspaces};

const DIST: &str = "dist/office";
/// Languages whose dictionary WordCraft takes only while it is built. Each adds up to 700 KB to the editor's
/// download, so not every language there is.
const BUILT_IN: [&str; 3] = ["fr", "nl", "pt-pt"];
/// What a release build packs. The server unpacks it for a browser that can't.
const PACKED: [&str; 7] = ["wasm", "js", "css", "ttf", "aff", "dic", "onnx"];

/// A release build is less than half the size but takes several times longer, and packs every file: only its `.br` stays.
pub fn build(release: bool, parts: &[&str]) -> Outcome {
    let pages: Vec<_> = workspaces::named(parts)?
        .iter()
        .flat_map(|w| w.pages.iter().map(|page| Path::new(w.folder).join(page)))
        .collect();
    data::fetch()?;
    let packs = packs()?;
    for page in pages {
        let mut trunk = Command::new("trunk");
        trunk.args(["build", "--locked", "--cargo-profile", if release { "web-release" } else { "web" }]);
        trunk.env("CRAFT_PROOF_PACKS_DIR", &packs).env("CRAFT_PROOF_EMBED_PACKS", BUILT_IN.join(","));
        // Only then does trunk run wasm-opt.
        if release {
            trunk.arg("--release");
        }
        run(trunk.current_dir(page).env_remove("NO_COLOR"))?;
    }
    // CI builds each editor's released page by itself, and packing these takes a minute.
    if release && !parts.is_empty() && !parts.contains(&"shared") {
        return pack();
    }
    for (folder, to) in [("fonts", "fonts"), ("dictionaries", "dictionaries"), ("models", "pdf/models")] {
        data::copy(folder, &Path::new(DIST).join(to))?;
    }
    if release { pack() } else { Ok(()) }
}

/// The folder of the built-in dictionaries, each with the description WordCraft's build asks for.
fn packs() -> Result<PathBuf, String> {
    let folder = std::path::absolute(Path::new(data::FOLDER).join("packs")).map_err(|e| format!("packs: {e}"))?;
    for locale in BUILT_IN {
        let file = folder.join(locale).join("pack.toml");
        let text = format!("locale = \"{locale}\"\nclass = \"Embeddable\"\n");
        // Writing the same text again would have the editor built anew.
        if std::fs::read_to_string(&file).ok().as_ref() != Some(&text) {
            std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        }
    }
    Ok(folder)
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
    let mut packed = file.as_os_str().to_owned();
    packed.push(".br");
    let mut brotli = Vec::new();
    let settings =
        brotli::enc::BrotliEncoderParams { quality: 11, lgwin: 22, size_hint: bytes.len(), ..Default::default() };
    brotli::BrotliCompress(&mut bytes.as_slice(), &mut brotli, &settings)?;
    std::fs::write(packed, brotli)?;
    std::fs::remove_file(file)
}
