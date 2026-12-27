//! Tries a check on every file of a folder: how well an editor keeps real files.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use crate::Unsafe;

fn walk(folder: &Path, is_ours: fn(&str) -> bool, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, is_ours, out);
        } else if is_ours(&path.to_string_lossy()) {
            out.push(path);
        }
    }
}

/// Checks the files in the folders named on the command line and prints each one that isn't safe.
pub fn sweep(is_ours: fn(&str) -> bool, check: fn(&str, &[u8]) -> Result<(), Unsafe>) {
    let mut files = Vec::new();
    for folder in std::env::args().skip(1) {
        walk(folder.as_ref(), is_ours, &mut files);
    }
    let (all, waiting, safe) = (files.len(), Mutex::new(files), Mutex::new(0));
    let next = || waiting.lock().ok()?.pop();
    let work = || {
        while let Some(path) = next() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let started = Instant::now();
            let result = std::fs::read(&path).map(|bytes| check(&name, &bytes));
            let ms = started.elapsed().as_millis();
            match result {
                Ok(Ok(())) => drop(safe.lock().map(|mut safe| *safe += 1)),
                Ok(Err(why)) => println!("{ms:>5} ms  {name}: {why}"),
                Err(e) => println!("{name}: {e}"),
            }
        }
    };
    // Half the processors, so the computer stays usable.
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(work);
        }
    });
    println!("{} of {all} files are safe to edit", safe.lock().map_or(0, |safe| *safe));
}
