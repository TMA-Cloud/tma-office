//! Check every Word file under a folder: `cargo run -p word-check --example sweep -- <folder>` in editors/word.

fn main() {
    office_package::sweep(word_check::is_word, word_check::safe_to_edit);
}
