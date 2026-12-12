//! Portable media notes: a text marker owns a dictionary and an XRECORD whose
//! bounded string groups contain the payload. Both DWG and DXF retain this chain.
use super::{Result, Session, Value, bad, json, str_param};
use crate::cmd::{curves::handle_param, file::base64_decode};
use cadcraft_doc::{Drawing, Handle, RawTag, foreign::ForeignObject};
use std::collections::HashMap;
use std::sync::Arc;

const KEY: &str = "CADFREEVIEW_MEDIA";
const MAX: usize = 8 * 1024 * 1024;

fn tag(code: i32, value: impl Into<String>) -> RawTag {
    RawTag { code, value: value.into() }
}

pub(super) fn add(s: &mut Session, p: &Value) -> Result<Value> {
    let kind = str_param(p, "format").unwrap_or("");
    let encoded = str_param(p, "data").unwrap_or("");
    if encoded.is_empty() || encoded.len() > MAX.div_ceil(3) * 4 {
        return Err(bad("markup.attach", "media must be between 1 byte and 8 MiB"));
    }
    let bytes = base64_decode(encoded).ok_or_else(|| bad("markup.attach", "invalid base64 data"))?;
    let valid = match kind {
        "jpg" => bytes.starts_with(&[255, 216, 255]),
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "m4a" => bytes.get(4..8) == Some(b"ftyp"),
        _ => false,
    };
    if !valid || bytes.len() > MAX {
        return Err(bad("markup.attach", "select a JPEG, PNG or MPEG-4 audio file up to 8 MiB"));
    }
    let label =
        str_param(p, "label").filter(|s| !s.trim().is_empty() && s.len() <= 200).unwrap_or(if kind == "m4a" { "Voice note" } else { "Photo" });
    let mut args = json!({"kind":"text","points":[&p["at"]],"text":label});
    if let Some(height) = p.get("height") {
        args["height"] = height.clone();
    }
    let result = super::markup::run(s, &args)?;
    let h = handle_param(&result, "handle").ok_or_else(|| bad("markup.attach", "could not place the marker"))?;
    let doc = s.doc_mut()?;
    let dict = doc.new_handle();
    let record = doc.new_handle();
    let f = Arc::make_mut(&mut doc.foreign);
    f.entities.entry(h).or_default().xdict = Some(dict);
    f.objects.push(ForeignObject {
        handle: dict,
        kind: "DICTIONARY".into(),
        tags: vec![
            tag(5, dict.hex()),
            tag(330, h.hex()),
            tag(100, "AcDbDictionary"),
            tag(280, "1"),
            tag(281, "1"),
            tag(3, KEY),
            tag(360, record.hex()),
        ],
    });
    let mut tags =
        vec![tag(5, record.hex()), tag(330, dict.hex()), tag(100, "AcDbXrecord"), tag(280, "1"), tag(1, kind), tag(90, bytes.len().to_string())];
    // Base64 is ASCII, so every chunk is a complete UTF-8 string.
    tags.extend(encoded.as_bytes().chunks(240).map(|part| tag(1, String::from_utf8_lossy(part).into_owned())));
    f.objects.push(ForeignObject { handle: record, kind: "XRECORD".into(), tags });
    Ok(result)
}

fn records(d: &Drawing) -> HashMap<Handle, &ForeignObject> {
    d.foreign.objects.iter().map(|o| (o.handle, o)).collect()
}

fn record<'a>(d: &Drawing, objects: &HashMap<Handle, &'a ForeignObject>, handle: Handle) -> Option<&'a ForeignObject> {
    let dict = objects.get(&d.foreign.entities.get(&handle)?.xdict?)?;
    if dict.kind != "DICTIONARY" {
        return None;
    }
    let pointer = dict.tags.windows(2).find(|w| w[0].code == 3 && w[0].value == KEY && matches!(w[1].code, 350 | 360))?;
    objects.get(&Handle::parse_hex(&pointer[1].value)?).copied().filter(|r| r.kind == "XRECORD")
}

pub(super) fn list(s: &mut Session, _: &Value) -> Result<Value> {
    let d = s.doc()?;
    let objects = records(d);
    let mut items = Vec::new();
    for &handle in d.foreign.entities.keys() {
        if let Some(e) = d.entity(handle)
            && let Some(r) = record(d, &objects, handle)
            && let Some(format) = r.tags.iter().find(|t| t.code == 1)
        {
            let label = match &e.kind {
                cadcraft_doc::EntityKind::Text(text) => text.value.as_str(),
                _ => "",
            };
            items.push(json!({"handle":handle.hex(),"format":format.value,"label":label}));
        }
    }
    Ok(json!(items))
}

pub(super) fn get(s: &mut Session, p: &Value) -> Result<Value> {
    let d = s.doc()?;
    let handle = handle_param(p, "handle").ok_or_else(|| bad("markup.media", "select a media note"))?;
    let r = record(d, &records(d), handle).ok_or_else(|| bad("markup.media", "attachment not found"))?;
    let n = r
        .tags
        .iter()
        .find(|t| t.code == 90)
        .and_then(|t| t.value.parse::<usize>().ok())
        .filter(|n| (1..=MAX).contains(n))
        .ok_or_else(|| bad("markup.media", "invalid attachment size"))?;
    let mut parts = r.tags.iter().filter(|t| t.code == 1);
    let format = parts
        .next()
        .map(|t| t.value.as_str())
        .filter(|f| matches!(*f, "png" | "jpg" | "m4a"))
        .ok_or_else(|| bad("markup.media", "unknown attachment type"))?;
    let len = n.div_ceil(3) * 4;
    let mut data = String::new();
    for part in parts {
        if data.len() + part.value.len() > len {
            return Err(bad("markup.media", "invalid attachment length"));
        }
        data.push_str(&part.value);
    }
    if data.len() != len || !base64_decode(&data).is_some_and(|b| b.len() == n) {
        return Err(bad("markup.media", "attachment data is incomplete"));
    }
    Ok(json!({"format":format,"data":data}))
}
