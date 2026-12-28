//! Which document a save is for, and where it goes.

/// Where a save of TMA Cloud's document goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Plan {
    /// Over the open file.
    Replace,
    NewFile,
    /// To this computer, since no new file can be made. The document stays unsaved.
    Copy,
    /// To this computer, because it is another kind of file, such as a PDF of the document.
    Export,
}

/// The open file, as far as a save cares.
pub(crate) struct Target<'a> {
    pub name: &'a str,
    pub view_only: bool,
    pub may_create: bool,
    pub can_write: fn(&str) -> bool,
}

impl Target<'_> {
    pub fn plan(&self, name: &str, save_as: bool) -> Plan {
        if save_as || self.view_only {
            if self.may_create && (self.can_write)(name) { Plan::NewFile } else { Plan::Copy }
        } else if name == self.name {
            Plan::Replace
        } else {
            Plan::Export
        }
    }
}

/// Which of the open documents a save is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// TMA Cloud's.
    Ours,
    /// One that was started or opened beside it.
    Other,
    /// Two have the name, so saving could put one over the other.
    Unclear,
}

/// The open documents, for an editor that names the document it saves and says no more.
#[derive(Debug, Default)]
pub struct OpenNames {
    pub ours: String,
    pub others: Vec<String>,
    /// Whether the one being saved is TMA Cloud's, going by which is in front; `None` when that says nothing.
    pub in_front: Option<bool>,
}

impl OpenNames {
    pub fn whose(&self, saved: &str) -> Whose {
        let is = |name: &str| stem(name) == stem(saved);
        match (is(&self.ours), self.others.iter().any(|other| is(other)), self.in_front) {
            (false, ..) => Whose::Other,
            (true, false, _) | (true, true, Some(true)) => Whose::Ours,
            (true, true, Some(false)) => Whose::Other,
            (true, true, None) => Whose::Unclear,
        }
    }
}

/// A name without what an editor adds or changes when it saves: the ending, and PdfCraft's word for a PDF with
/// parts blacked out.
fn stem(name: &str) -> &str {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    stem.strip_suffix("_Redacted").unwrap_or(stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_open_file_under_its_own_name_is_replaced() {
        let plan = |view_only, may_create, name: &str, save_as| {
            let can_write = |name: &str| name.ends_with(".docx");
            Target { name: "Plan.docx", view_only, may_create, can_write }.plan(name, save_as)
        };
        assert_eq!(plan(false, true, "Plan.docx", false), Plan::Replace);
        assert_eq!(plan(false, false, "Plan.docx", false), Plan::Replace);
        assert_eq!(plan(false, true, "Plan.pdf", false), Plan::Export);
        assert_eq!(plan(false, true, "Plan.docx", true), Plan::NewFile);
        assert_eq!(plan(false, false, "Plan.docx", true), Plan::Copy, "no new files allowed");
        assert_eq!(plan(false, true, "Plan.pdf", true), Plan::Copy, "the page can't open that again");
        assert_eq!(plan(true, true, "Plan.docx", false), Plan::NewFile, "never over one that may only be read");
        assert_eq!(plan(true, false, "Plan.docx", false), Plan::Copy);
    }

    #[test]
    fn a_document_beside_it_is_not_taken_for_it() {
        let mut open = OpenNames { ours: "Bill.pdf".into(), others: vec!["Untitled.pdf".into()], in_front: Some(true) };
        assert_eq!(open.whose("Bill.pdf"), Whose::Ours);
        assert_eq!(open.whose("Bill_Redacted.pdf"), Whose::Ours);
        assert_eq!(open.whose("Untitled.pdf"), Whose::Other, "also while ours still is in front");
        open.in_front = Some(false);
        assert_eq!(open.whose("Bill.pdf"), Whose::Ours, "saved while it closes behind another");

        open.others.push("Bill.pdf".into());
        assert_eq!(open.whose("Bill.pdf"), Whose::Other);
        open.in_front = Some(true);
        assert_eq!(open.whose("Bill.pdf"), Whose::Ours);
        open.in_front = None;
        assert_eq!(open.whose("Bill.pdf"), Whose::Unclear);
    }
}
