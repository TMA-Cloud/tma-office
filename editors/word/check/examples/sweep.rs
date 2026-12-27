//! Check every Word file under a folder: `cargo run -p word-check --example sweep -- <folder>` in editors/word.

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else if path
            .extension()
            .is_some_and(|e| ["docx", "docm", "dotx", "dotm"].iter().any(|x| e.eq_ignore_ascii_case(x)))
        {
            out.push(path);
        }
    }
}

fn main() {
    let mut files = Vec::new();
    for dir in std::env::args().skip(1) {
        walk(dir.as_ref(), &mut files);
    }
    let mut ok = 0;
    for path in &files {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let started = std::time::Instant::now();
        let result = std::fs::read(path).map(|b| word_check::safe_to_edit(&name, &b));
        let ms = started.elapsed().as_millis();
        match result {
            Ok(Ok(())) => ok += 1,
            Ok(Err(why)) => println!("{ms:>5} ms  {name}: {why:?}"),
            Err(e) => println!("{name}: {e}"),
        }
    }
    println!("{ok} of {} files are safe to edit", files.len());
}
