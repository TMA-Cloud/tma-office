//! How a picture or a shape looks, which Word and Excel files write in the same way.

use quick_xml::events::BytesStart;

use crate::{attribute, is_on};

/// The look one element of a drawing gives, if a person can see it: the words for it, and which look exactly.
pub fn drawn(around: &[String], element: &BytesStart<'_>) -> Option<(&'static str, String)> {
    let of_a_picture = around.iter().any(|name| name == "pic");
    let what = if of_a_picture { "the formatting of a picture" } else { "the formatting of a shape" };
    let value = |key| attribute(element, key);
    let not_zero = |key| value(key).is_some_and(|v| v.parse() != Ok(0.0));
    let local = element.local_name();
    let look = match (around.last()?.as_str(), local.as_ref()) {
        ("blip", name @ ("grayscl" | "biLevel" | "duotone" | "clrChange")) => name.into(),
        ("blip", "lum") if not_zero("bright") || not_zero("contrast") => "lum".into(),
        ("blip", "alphaModFix") if value("amt").is_some_and(|amount| amount != "100000") => "transparent".into(),
        ("blipFill", "srcRect") if ["l", "t", "r", "b"].into_iter().any(not_zero) => "cropped".into(),
        ("effectLst", "outerShdw" | "prstShdw") => "shadow".into(),
        ("effectLst", name @ ("innerShdw" | "glow" | "softEdge" | "reflection" | "blur")) => name.into(),
        ("scene3d", "camera") if value("prst").is_some_and(|kind| kind != "orthographicFront") => {
            "turned in space".into()
        }
        ("sp3d", "bevelT" | "bevelB") => "bevel".into(),
        ("spPr", "sp3d") if not_zero("extrusionH") => "depth".into(),
        ("spPr", "xfrm") if not_zero("rot") || is_on(value("flipH")) || is_on(value("flipV")) => "turned".into(),
        ("spPr", "custGeom") => "drawn by hand".into(),
        ("spPr", "prstGeom") => value("prst").filter(|shape| shape != "rect")?,
        // Behind a picture nobody sees one.
        ("spPr", name @ ("solidFill" | "gradFill" | "pattFill" | "blipFill")) if !of_a_picture => name.into(),
        ("ln", name @ ("solidFill" | "gradFill" | "pattFill")) => format!("{name} line"),
        ("ln", "prstDash") => value("val").filter(|dash| dash != "solid")?,
        _ => return None,
    };
    Some((what, look))
}
