//! The release notes in `changelog/`: one Markdown file per version. The Release workflow publishes
//! the file as it is, so a mistake here shows there.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::Outcome;

const GROUPS: &[&str] = &["Changed", "Added", "Removed", "Fixed"];

type Version = (u64, u64, u64);

fn parse_version(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|p| p.parse().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// What is wrong with the notes of `version`, as `line: message`.
fn file_problems(version: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut needs_group = true;
    let mut group: Option<usize> = None;
    let mut entries = 1;
    if text.lines().next() != Some(&format!("# {version}")) {
        out.push(format!("1: the first line must be \"# {version}\""));
    }
    for (line, number) in text.lines().zip(1..).skip(1) {
        let mut problem = |what: String| out.push(format!("{number}: {what}"));
        if let Some(name) = line.strip_prefix("## ") {
            let place = GROUPS.iter().position(|g| *g == name);
            if place.is_none() || place <= group {
                problem(format!("\"{name}\" is unknown, repeated or out of order; use {}", GROUPS.join(", ")));
            }
            if entries == 0 {
                problem("the group above has no entries".into());
            }
            (group, entries, needs_group) = (place, 0, false);
        } else if line.starts_with("- ") {
            entries += 1;
            if needs_group {
                problem("an entry must be in a group, such as \"## Fixed\"".into());
            }
        } else if !line.is_empty() && !line.starts_with("> ") {
            problem("an entry is one line starting with \"- \", however long".into());
        }
    }
    if entries == 0 {
        out.push(format!("{}: the last group has no entries", text.lines().count()));
    }
    out
}

/// What is wrong between the files there are and the version being worked on.
fn set_problems(current: &str, files: &BTreeSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    if !files.contains(current) {
        out.push(format!("{current}.md is missing"));
    }
    for file in files.iter().filter(|f| parse_version(f).is_none_or(|v| Some(v) > parse_version(current))) {
        out.push(format!("{file}.md is not a version up to {current}, the one in Cargo.toml"));
    }
    out
}

/// Fails with every mistake in `changelog/`.
pub fn check() -> Outcome {
    let read = |path: PathBuf| std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()));
    let manifest = read("Cargo.toml".into())?;
    let current = manifest.lines().find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"')).unwrap_or_default();
    let files: BTreeSet<String> = std::fs::read_dir("changelog")
        .map_err(|e| format!("changelog: {e}"))?
        .flatten()
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".md")?.to_string()))
        .filter(|name| name != "README")
        .collect();
    let mut out: Vec<String> = set_problems(current, &files).iter().map(|what| format!("changelog: {what}")).collect();
    for file in &files {
        let path = format!("changelog/{file}.md");
        out.extend(file_problems(file, &read(path.clone().into())?).iter().map(|what| format!("{path}:{what}")));
    }
    if out.is_empty() { Ok(()) } else { Err(out.join("\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_being_worked_on_is_the_newest_file() {
        let problems = |names: &[&str]| set_problems("0.1.10", &names.iter().map(|n| n.to_string()).collect()).len();
        assert_eq!(problems(&["0.1.9", "0.1.10"]), 0);
        assert_eq!(problems(&["0.1.9"]), 1, "raised without starting the file");
        assert_eq!(problems(&["0.1.10", "0.1.11"]), 1, "a file started without raising the version");
        assert_eq!(problems(&["0.1.10", "notes"]), 1);
    }

    #[test]
    fn notes_are_one_line_entries_in_ordered_groups() {
        let problems = |text: &str| file_problems("0.1.1", text).len();
        assert_eq!(problems("# 0.1.1\n"), 0, "a version just started has no notes yet");
        assert_eq!(problems("# 0.1.1\n\n> Read this.\n\n## Changed\n\n- One\n\n## Fixed\n\n- Two\n"), 0);
        assert_eq!(problems("# 0.1.0\n"), 1);
        assert_eq!(problems(""), 1);
        assert_eq!(problems("# 0.1.1\n\n## Fixed\n\n- One\n\n## Changed\n\n- Two\n"), 1);
        assert_eq!(problems("# 0.1.1\n\n## Improved\n\n- One\n"), 1);
        assert_eq!(problems("# 0.1.1\n\n## Fixed\n\n- One that goes\n  on\n"), 1);
        assert_eq!(problems("# 0.1.1\n\n- One\n"), 1);
        assert_eq!(problems("# 0.1.1\n\n## Fixed\n"), 1);
    }
}
