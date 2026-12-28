//! Open and save one file unchanged, to compare by hand: `resave <in> <out>`.
use gridcraft_engine::io;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let [_, from, to] = args.as_slice() else { return Err("resave <in> <out>".into()) };
    let (workbook, warnings) = io::open_bytes(from, &std::fs::read(from)?)?;
    warnings.iter().for_each(|warning| println!("{warning}"));
    Ok(std::fs::write(to, io::save_bytes(&workbook, to)?)?)
}
