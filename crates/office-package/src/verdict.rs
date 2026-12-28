use std::fmt;

/// Why a file opens view-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsafe {
    /// Not a file this editor can write (an old format, a password, a damaged file).
    Unreadable(String),
    /// The editor refuses to save it.
    CannotSave(String),
    /// Saving would drop these.
    Loses(Vec<String>),
}

impl Unsafe {
    /// The reason in a person's words; `file` is what they call it, such as "document".
    pub fn why(&self, file: &str) -> String {
        match self {
            Self::Unreadable(_) => "This file can't be edited here.".into(),
            Self::CannotSave(_) => format!("This {file} uses something the editor can't save yet."),
            Self::Loses(what) => format!("Editing would remove {} from this {file}.", listed(what)),
        }
    }
}

/// For the log; people read [`Unsafe::why`].
impl fmt::Display for Unsafe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(e) => write!(f, "can't be read: {e}"),
            Self::CannotSave(e) => write!(f, "can't be saved: {e}"),
            Self::Loses(what) => write!(f, "loses {}", listed(what)),
        }
    }
}

/// Ok when what `save` makes of a file has all that `before`, the file, has: `read` takes one apart, and
/// `missing` says what the first has and the second doesn't.
pub fn compare<T>(
    before: &[u8],
    save: impl FnOnce() -> Result<Vec<u8>, Unsafe>,
    read: fn(&[u8]) -> Result<T, String>,
    missing: fn(&T, &T) -> Vec<String>,
) -> Result<(), Unsafe> {
    // First, as it stops at files too large for an editor.
    let before = read(before).map_err(Unsafe::Unreadable)?;
    let lost = missing(&before, &read(&save()?).map_err(Unsafe::CannotSave)?);
    if lost.is_empty() { Ok(()) } else { Err(Unsafe::Loses(lost)) }
}

/// "a table", "a table and a field", "a table, a field and a picture".
fn listed(what: &[String]) -> String {
    match what {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => what.concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn losses_read_as_a_sentence() {
        let why = |what: &[&str]| Unsafe::Loses(what.iter().map(|s| s.to_string()).collect()).why("document");
        assert_eq!(why(&["a table"]), "Editing would remove a table from this document.");
        assert_eq!(
            why(&["a table", "a field", "a picture"]),
            "Editing would remove a table, a field and a picture from this document."
        );
    }
}
