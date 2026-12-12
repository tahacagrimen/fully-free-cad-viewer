//! Place a review annotation on its own layer as one undoable drawing operation.

use super::{Result, Session, Value, bad, json, points_param, str_param};
use crate::cmd::find_command;

const LAYER: &str = "Markup";

pub(super) fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let kind = str_param(p, "kind").unwrap_or("");
    let points = points_param(p, "points").ok_or_else(|| bad("markup", "points are required"))?;
    let first = points.first().ok_or_else(|| bad("markup", "pick a point"))?;
    let text = str_param(p, "text").unwrap_or("").trim();
    let (command, mut args) = match (kind, points.as_slice()) {
        ("text", [at]) if !text.is_empty() => ("text", json!({"at":at,"text":text})),
        ("leader", [a, b]) if a != b && !text.is_empty() => ("leader", json!({"points":[a,b],"text":text})),
        ("freehand", pts) if (2..=65_536).contains(&pts.len()) && pts.iter().any(|p| p != first) => ("pline", json!({"vertices":pts,"width":0})),
        ("line", [a, b]) if a != b => ("line", json!({"points":[a,b]})),
        ("arrow", [tail, tip]) if tail != tip => ("leader", json!({"points":[tip,tail]})),
        ("rectangle" | "cloud" | "ellipse", [a, b]) if a.x != b.x && a.y != b.y => {
            let delta = *b - *a;
            let (w, h) = (delta.x.abs(), delta.y.abs());
            match kind {
                "ellipse" => {
                    let major = if w >= h { [w / 2.0, 0.0] } else { [0.0, h / 2.0] };
                    ("ellipse", json!({"center":(*a+*b)*0.5,"major":major,"ratio":w.min(h)/w.max(h)}))
                }
                "cloud" => ("revcloud", json!({"p1":a,"p2":b,"arcLength":w.min(h)/6.0})),
                _ => ("rectang", json!({"p1":a,"p2":b,"fillet":0.0,"chamfer":[0,0],"width":0,"rotation":0})),
            }
        }
        _ => return Err(bad("markup", "provide the annotation text and distinct points required by this tool")),
    };
    if command == "text"
        && let Some(height) = p.get("height")
    {
        args["height"] = height.clone();
    }
    let before = s.state()?.doc.clone();
    if before.layer(LAYER).is_some_and(|l| l.locked || !l.on || l.frozen) {
        return Err(bad("markup", "show, thaw and unlock the Markup layer before adding annotations"));
    }
    let spec = find_command(command).ok_or_else(|| bad("markup", "drawing command unavailable"))?;
    let current = before.header.str("CLAYER", "0");
    let doc = s.doc_mut()?;
    doc.ensure_layer(LAYER);
    doc.header.set_str("CLAYER", LAYER);
    // The enclosing command owns the undo snapshot, including creation of the layer.
    let result = (spec.run)(s, &args);
    if result.is_ok() {
        s.doc_mut()?.header.set_str("CLAYER", &current);
    } else {
        s.state_mut()?.restore_drawing(before);
    }
    result
}
