//! Finding words in the document's own text, so a phrase is found across lines and formatting too.

use std::ops::Range;

/// Every place `wanted` is in `text`, whatever its case and its quotes; a run of spaces matches any other.
pub fn places(text: &str, wanted: &str) -> Vec<Range<usize>> {
    let wanted: Vec<char> = folded(wanted.trim()).map(|(_, c)| c).collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let text_end = text.len();
    let text: Vec<(usize, char)> = folded(text).collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at + wanted.len() <= text.len() {
        if text[at..].iter().zip(&wanted).all(|((_, a), b)| a == b) {
            let next = at + wanted.len();
            // One letter may fold to two; a match ends after the whole letter.
            let last = text[next - 1].0;
            let end = text[next..].iter().map(|(start, _)| *start).find(|start| *start > last).unwrap_or(text_end);
            found.push(text[at].0..end);
            at = next;
        } else {
            at += 1;
        }
    }
    found
}

/// The letters in lower case with where each came from, a run of spaces as one. What a keyboard doesn't type
/// is as it does, and what nobody sees is left out.
fn folded(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut space = false;
    text.char_indices()
        .filter(|(_, c)| !is_unseen(*c))
        .filter(move |(_, c)| {
            let again = c.is_whitespace() && space;
            space = c.is_whitespace();
            !again
        })
        .flat_map(|(at, c)| {
            let c = match c {
                c if c.is_whitespace() => ' ',
                '\u{2018}'..='\u{201b}' => '\'',
                '\u{201c}'..='\u{201f}' => '"',
                '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
                c => c,
            };
            c.to_lowercase().map(move |c| (at, c))
        })
}

/// Pictures' places, soft hyphens, joiners and marks for the direction of text.
fn is_unseen(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{fffc}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found<'a>(text: &'a str, wanted: &str) -> Vec<&'a str> {
        places(text, wanted).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn case_and_spacing_do_not_matter() {
        assert_eq!(found("The end. THE END of the  end", " the end "), ["The end", "THE END", "the  end"]);
        assert_eq!(found("\u{130}stanbul \u{c4}pfel", "\u{e4}PFEL"), ["\u{c4}pfel"]);
        assert_eq!(
            found("I\u{307}x \u{130}x", "\u{130}"),
            ["I\u{307}", "\u{130}"],
            "a letter that folds to two is taken whole"
        );
        assert_eq!(found("aaaa", "aa"), ["aa", "aa"], "matches don't overlap");
        assert!(found("text", "  ").is_empty());
    }

    #[test]
    fn typed_signs_find_the_printed_ones() {
        assert_eq!(
            found("it\u{2019}s \u{201c}so\u{201d} 9\u{2013}5", "it's \"so\" 9-5"),
            ["it\u{2019}s \u{201c}so\u{201d} 9\u{2013}5"]
        );
        assert_eq!(found("it's", "it\u{2019}s"), ["it's"]);
    }

    #[test]
    fn what_nobody_sees_is_passed_over() {
        assert_eq!(found("co\u{ad}op\u{ad}erate", "cooperate"), ["co\u{ad}op\u{ad}erate"]);
        assert_eq!(found("a \u{fffc} b", "a b"), ["a \u{fffc} b"]);
        assert!(found("a\u{fffc}b", "\u{fffc}").is_empty());
    }
}
