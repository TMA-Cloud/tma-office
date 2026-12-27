//! Word lists for spelling, fetched for the languages a document is written in. English, French,
//! Dutch and European Portuguese are built into the editor: the last three can't be given to
//! WordCraft later.

use std::cell::RefCell;
use std::collections::BTreeSet;

use wordcraft_engine::proof::{self, ProofLang};

const FOLDER: &str = "/office/dictionaries/";

thread_local! {
    /// Dictionaries fetched, or being fetched, on this page.
    static ASKED: RefCell<BTreeSet<&'static str>> = const { RefCell::new(BTreeSet::new()) };
}

/// Fetches what these languages (as BCP 47 tags) need and the page doesn't have yet, and answers whether
/// anything came. Text in a language without one is left unchecked, as the status bar says.
pub async fn load_for(tags: &[String]) -> bool {
    let files: BTreeSet<_> = tags.iter().filter_map(|tag| file_of(ProofLang::from_tag(Some(tag)))).collect();
    let mut any = false;
    for file in files {
        if !ASKED.with(|asked| asked.borrow_mut().insert(file)) {
            continue;
        }
        match load(file).await {
            Ok(()) => any = true,
            Err(e) => {
                log::warn!("{file} spelling: {e}");
                ASKED.with(|asked| asked.borrow_mut().remove(file));
            }
        }
    }
    any
}

async fn load(file: &str) -> Result<(), String> {
    let read = async |extension| {
        let bytes = tma_host::fetch_file(&format!("{FOLDER}{file}.{extension}")).await.map_err(|e| e.message)?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    };
    let (aff, dic) = (read("aff").await?, read("dic").await?);
    install(file, &aff, &dic)?;
    // Installing alone doesn't have the text checked again; a changed word list does.
    const NONE: &str = "tma-office";
    proof::add_word(NONE);
    proof::remove_word(NONE);
    Ok(())
}

/// The language's file on the server.
fn file_of(lang: ProofLang) -> Option<&'static str> {
    Some(match lang {
        ProofLang::Es | ProofLang::EsMx | ProofLang::Es419 | ProofLang::EsUy => "es",
        ProofLang::Hr => "hr",
        ProofLang::Pl => "pl",
        ProofLang::Pt => "pt",
        ProofLang::Ru => "ru",
        ProofLang::Tr => "tr",
        _ => return None,
    })
}

fn install(file: &str, aff: &str, dic: &str) -> Result<(), String> {
    match file {
        "es" => [ProofLang::Es, ProofLang::EsMx, ProofLang::Es419, ProofLang::EsUy]
            .into_iter()
            .try_for_each(|lang| proof::es::install_dictionary(lang, aff, dic)),
        "hr" => proof::hr::install_dictionary(aff, dic),
        "pl" => proof::pl::install_dictionary(aff, dic),
        "pt" => proof::pt::install_dictionary(aff, dic),
        "ru" => proof::ru::install_dictionary(aff, dic),
        "tr" => proof::tr::install_dictionary(aff, dic),
        _ => Err("no such dictionary".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the same files the server hands out, as `cargo xtask data` leaves them.
    #[test]
    fn every_dictionary_knows_its_language() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../target/data/dictionaries/");
        for (tag, right, wrong) in [
            ("es-ES", "montaña", "montañña"),
            ("es-MX", "computadora", "conputadora"),
            ("hr-HR", "knjiga", "knjjiga"),
            ("pl-PL", "książka", "ksiązka"),
            ("pt-BR", "coração", "corasão"),
            ("ru-RU", "молоко", "малако"),
            ("tr-TR", "kitaplar", "kitapplar"),
        ] {
            let lang = ProofLang::from_tag(Some(tag));
            let file = file_of(lang).unwrap();
            let read = |extension| std::fs::read_to_string(format!("{folder}{file}.{extension}")).unwrap();
            install(file, &read("aff"), &read("dic")).unwrap();
            assert!(proof::is_correct_in(right, lang), "{right}");
            assert!(!proof::is_correct_in(wrong, lang), "{wrong}");
        }
    }
}
