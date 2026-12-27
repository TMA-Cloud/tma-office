//! Open and save one file unchanged, to compare by hand: `resave <in> <out>`.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let [_, from, to] = args.as_slice() else { return Err("resave <in> <out>".into()) };
    Ok(std::fs::write(to, wordcraft_docx::write(&wordcraft_docx::read(&std::fs::read(from)?)?)?)?)
}
