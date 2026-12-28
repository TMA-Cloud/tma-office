//! Open and save one file unchanged, to compare by hand: `resave <in> <out>`.
use deckcraft_engine::cmd::file;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let [_, from, to] = args.as_slice() else { return Err("resave <in> <out>".into()) };
    let (presentation, damage) = file::open_checked(from, &std::fs::read(from)?)?;
    println!("{damage:?}");
    Ok(std::fs::write(to, file::save_bytes(&presentation, file::format_for_path(to))?)?)
}
