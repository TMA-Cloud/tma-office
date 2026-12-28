//! Formatting inside a cell: stretches of its text that look different from the cell itself.

use std::collections::BTreeSet;

use office_package::{BytesStart, attribute, elements, text_of};

/// How letters look, as far as a person sees it; `None` is what the file leaves open.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Look {
    /// Bold, underlined and so on, each with its kind.
    marks: BTreeSet<String>,
    font: Option<String>,
    size: Option<f64>,
    /// `None` is black, which files write in several ways.
    color: Option<String>,
}

impl Look {
    fn add(&mut self, element: &BytesStart<'_>) {
        let value = attribute(element, "val");
        let name = element.local_name();
        match name.as_ref() {
            "b" | "i" | "strike" | "outline" | "shadow" | "u" | "vertAlign" => match value.as_deref() {
                Some("0" | "false" | "none" | "baseline") => {}
                None | Some("1" | "true" | "single") => drop(self.marks.insert(name.as_ref().into())),
                Some(kind) => drop(self.marks.insert(format!("{} {kind}", name.as_ref()))),
            },
            "rFont" | "name" => self.font = value.map(|font| font.to_lowercase()),
            "sz" => self.size = value.and_then(|size| size.parse().ok()),
            "color" => self.color = color(element),
            _ => {}
        }
    }

    /// Whether text of this look stands out in a cell of that one.
    fn differs_from(&self, cell: &Self) -> bool {
        fn differ<T: PartialEq>(a: &Option<T>, b: &Option<T>) -> bool {
            a.is_some() && b.is_some() && a != b
        }
        self.marks != cell.marks
            || self.color != cell.color
            || differ(&self.font, &cell.font)
            || differ(&self.size, &cell.size)
    }
}

fn color(element: &BytesStart<'_>) -> Option<String> {
    let [rgb, theme, indexed] = ["rgb", "theme", "indexed"].map(|key| attribute(element, key));
    let tint = attribute(element, "tint").and_then(|t| t.parse::<f64>().ok()).filter(|t| *t != 0.0);
    // The theme's second color, and 8 and 64 of the old palette, are the text's own black.
    let is_black = rgb.as_deref().is_some_and(|rgb| rgb.ends_with("000000"))
        || theme.as_deref() == Some("1")
        || matches!(indexed.as_deref(), Some("8" | "64"));
    let color = rgb.or(theme.map(|n| format!("theme {n}"))).or(indexed.map(|n| format!("indexed {n}")))?;
    (tint.is_some() || !is_black).then(|| format!("{color} {tint:?}"))
}

/// The look of each cell style, by the number cells use for it.
pub fn styles(xml: &[u8]) -> Result<Vec<Look>, String> {
    let (mut fonts, mut used): (Vec<Look>, Vec<usize>) = Default::default();
    let mut part = String::new();
    elements(xml, |element| match element.local_name().as_ref() {
        name @ ("numFmts" | "fonts" | "fills" | "borders" | "cellStyleXfs" | "cellXfs" | "cellStyles" | "dxfs") => {
            part = name.into();
        }
        "font" if part == "fonts" => fonts.push(Look::default()),
        "xf" if part == "cellXfs" => {
            used.push(attribute(element, "fontId").and_then(|id| id.parse().ok()).unwrap_or_default());
        }
        _ if part == "fonts" => {
            if let Some(font) = fonts.last_mut() {
                font.add(element);
            }
        }
        _ => {}
    })?;
    Ok(used.into_iter().map(|id| fonts.get(id).cloned().unwrap_or_default()).collect())
}

/// The looks set inside each `unit` element, `si` or `c`; spaces have none.
pub fn inside(xml: &[u8], unit: &str) -> Result<Vec<Vec<Look>>, String> {
    let mut units: Vec<Vec<(usize, Look)>> = Vec::new();
    let (mut runs, mut in_look, mut any) = (0usize, false, false);
    elements(xml, |element| {
        let last = units.last_mut();
        match element.local_name().as_ref() {
            name if name == unit => units.push(Vec::new()),
            "r" => runs += 1,
            "rPr" => {
                last.into_iter().for_each(|unit| unit.push((runs, Look::default())));
                (in_look, any) = (true, true);
                return;
            }
            name if in_look && !matches!(name, "t" | "rPh") => {
                if let Some((_, look)) = last.and_then(|unit| unit.last_mut()) {
                    look.add(element);
                }
                return;
            }
            _ => {}
        }
        in_look = false;
    })?;
    let mut blank = BTreeSet::new();
    if any {
        text_of(xml, "r", &["t"], &["rPh"], |nth, text| {
            if text.trim().is_empty() {
                blank.insert(nth + 1);
            }
        })?;
    }
    let seen = |unit: Vec<(usize, Look)>| {
        unit.into_iter().filter(|(run, _)| !blank.contains(run)).map(|(_, look)| look).collect()
    };
    Ok(units.into_iter().map(seen).collect())
}

/// Whether one of these looks stands out in a cell of the style numbered `style`.
pub fn stand_out(looks: &[Look], styles: &[Look], style: usize) -> bool {
    let plain = Look::default();
    let cell = styles.get(style).unwrap_or(&plain);
    looks.iter().any(|look| look.differs_from(cell))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLES: &str = r#"<styleSheet><fonts><font><sz val="11"/><color theme="1"/><name val="Calibri"/><family val="2"/></font>
        <font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills/><cellStyleXfs><xf fontId="1"/></cellStyleXfs>
        <cellXfs><xf fontId="0"/><xf fontId="1"/></cellXfs><dxfs><dxf><font><i/></font></dxf></dxfs></styleSheet>"#;

    fn formatted(runs: &str, style: usize) -> bool {
        let looks = inside(format!("<sst><si/><si>{runs}</si></sst>").as_bytes(), "si").unwrap();
        stand_out(&looks[1], &styles(STYLES.as_bytes()).unwrap(), style)
    }

    #[test]
    fn a_run_counts_when_it_looks_different_from_its_cell() {
        let bold = "<r><t>Net </t></r><r><rPr><b/></rPr><t>total</t></r>";
        assert!(formatted(bold, 0) && !formatted(bold, 1));
        for look in [r#"<color rgb="FFFF0000"/>"#, r#"<sz val="8"/>"#, r#"<rFont val="Arial"/>"#, "<u/>"] {
            assert!(formatted(&format!("<r><rPr>{look}</rPr><t>a</t></r>"), 0), "{look}");
        }
    }

    #[test]
    fn a_look_nobody_can_tell_from_the_cells_does_not_count() {
        let same =
            r#"<rPr><sz val="11.0"/><color rgb="FF000000"/><rFont val="calibri"/><charset val="1"/><b val="0"/></rPr>"#;
        assert!(!formatted(&format!("<r>{same}<t>a</t></r>"), 0));
        assert!(!formatted("<r><t>a</t></r><r><rPr><b/></rPr><t> </t></r>", 0), "a bold space");
        assert!(!formatted("<t>a</t><rPh><t>b</t></rPh>", 0), "plain text");
    }
}
