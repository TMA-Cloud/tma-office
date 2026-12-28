//! The few looks DeckCraft doesn't keep.
//!
//! It also drops whether PowerPoint takes personal details out when saving. That is left out, as every template of
//! Microsoft sets it and nothing on a slide changes.

use office_package::{BytesStart, attribute, is_on};

/// What one element of a slide sets, as far as a save may change it: the words for it, and which exactly.
pub fn of_a_slide(around: &[String], element: &BytesStart<'_>) -> Vec<(&'static str, String)> {
    let value = |key| attribute(element, key);
    let inside = around.last().map_or("", String::as_str);
    let name = element.local_name();
    let look = |what, which: &str| vec![(what, which.to_owned())];
    match name.as_ref() {
        // Other programs forbid less, which nobody chose.
        locks if locks.ends_with("Locks") => ["noMove", "noSelect", "noResize", "noTextEdit", "noUngrp", "noCrop"]
            .into_iter()
            .filter(|key| is_on(value(key)))
            .map(|key| ("a lock on a shape", key.to_owned()))
            .collect(),
        "blur" if inside == "effectLst" => look("an effect on a shape", "blur"),
        "outerShdw" | "innerShdw" | "glow" | "reflection" if around.iter().any(|name| name == "tblPr") => {
            look("an effect on a table", name.as_ref())
        }
        "cell3D" => look("an effect on a table", "3-D"),
        "solidFill" | "gradFill" if inside == "uLn" => look("the color of an underline", "color"),
        "wheel" => vec![("a transition", format!("{} spokes", value("spokes").as_deref().unwrap_or("4")))],
        "cTn" => ["accel", "decel", "autoRev", "repeatCount"]
            .into_iter()
            .filter(|key| value(key).is_some_and(|v| v != "0" && v != "false"))
            .map(|key| ("the timing of an animation", key.to_owned()))
            .collect(),
        _ => Vec::new(),
    }
}
