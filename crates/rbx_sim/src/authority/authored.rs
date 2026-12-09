//! What a place's own attributes keep under Server Authority. Studio lets
//! any number be set while editing; the PredictedAttributes golden's
//! authored folders show the server and its clients with fewer: names and
//! string values past 50 characters gone, entries from the front while
//! they fit 1024 bytes, then only the last 63.

use rbx_dom::{Instance, Ref, Variant, WeakDom};

/// SetAttribute's own limits (`rbx_lua`'s `authority_*_limits`).
const TEXT: usize = 50;
const PAYLOAD: usize = 1024;
/// One less than SetAttribute allows: the golden's 64 authored kept 63.
const KEPT: usize = 63;

/// Why Server Authority drops one of a place's own attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropped {
    /// Its name is over 50 characters.
    Name,
    /// Its string value is over 50 characters.
    Value,
    /// The attributes before it already fill 1024 bytes.
    Payload,
    /// More than 63 come after it.
    Count,
}

/// What Server Authority makes of each entry of `blob`, in its order:
/// kept, or why it goes. `None` when it can't be read.
pub fn sorted(blob: &Variant) -> Option<Vec<(String, Option<Dropped>)>> {
    let mut out = Vec::new();
    rbx_dom::attributes::keep_entries(blob, |entries| {
        out = judge(entries);
        Vec::new()
    })?;
    Some(out)
}

fn judge(entries: &[(String, Variant, Vec<u8>)]) -> Vec<(String, Option<Dropped>)> {
    let mut payload = 0;
    let mut out: Vec<(String, Option<Dropped>)> = entries
        .iter()
        .map(|(name, value, raw)| {
            // The count's byte for each entry is in the payload too.
            let cost = raw.len() + 1;
            let dropped = if name.len() > TEXT {
                Some(Dropped::Name)
            } else if matches!(value, Variant::String(text) if text.len() > TEXT) {
                Some(Dropped::Value)
            } else if payload + cost > PAYLOAD {
                Some(Dropped::Payload)
            } else {
                payload += cost;
                None
            };
            (name.clone(), dropped)
        })
        .collect();
    let kept = out.iter().filter(|e| e.1.is_none()).count();
    for entry in out
        .iter_mut()
        .filter(|e| e.1.is_none())
        .take(kept.saturating_sub(KEPT))
    {
        entry.1 = Some(Dropped::Count);
    }
    out
}

/// `blob` trimmed to what Server Authority keeps of it; `None` when it
/// keeps it whole or can't read it.
pub(crate) fn trim(blob: &Variant) -> Option<Variant> {
    let mut whole = true;
    let trimmed = rbx_dom::attributes::keep_entries(blob, |entries| {
        let judged = judge(entries);
        whole = judged.iter().all(|e| e.1.is_none());
        (0..entries.len())
            .filter(|&i| judged[i].1.is_none())
            .collect()
    })?;
    (!whole).then_some(trimmed)
}

/// Trims every instance's attributes in `dom`, as a Server Authority server
/// starts.
pub(crate) fn trim_all(dom: &mut WeakDom) {
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    let mut trimmed = Vec::new();
    while let Some(r) = stack.pop() {
        let Some(instance) = dom.get(r) else { continue };
        stack.extend(instance.children());
        if let Some(blob) = attributes(instance).and_then(trim) {
            trimmed.push((r, blob));
        }
    }
    for (r, blob) in trimmed {
        let _ = dom.set_property(r, "AttributesSerialize", blob);
    }
}

fn attributes(instance: &Instance) -> Option<&Variant> {
    instance.properties().get("AttributesSerialize")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob(entries: &[(String, Variant)]) -> Variant {
        entries
            .iter()
            .fold(None, |blob, (name, value)| {
                rbx_dom::attributes::set_attribute(blob.as_ref(), name, Some(value), None)
            })
            .unwrap()
    }

    fn names(blob: &Variant) -> Vec<String> {
        rbx_dom::attributes::decode(Some(blob))
            .into_keys()
            .collect()
    }

    #[test]
    fn past_63_the_first_go() {
        let many = |n: u32| {
            blob(
                &(1..=n)
                    .map(|i| (format!("A{i:02}"), Variant::Bool(true)))
                    .collect::<Vec<_>>(),
            )
        };
        assert!(trim(&many(63)).is_none());
        let kept = names(&trim(&many(70)).unwrap());
        assert_eq!(kept.len(), 63);
        assert_eq!(kept[0], "A08");
    }

    #[test]
    fn long_text_goes_and_the_payload_stops_at_1024() {
        let kept = names(
            &trim(&blob(&[
                ("A01".into(), Variant::Float64(1.0)),
                ("n".repeat(51), Variant::Float64(1.0)),
                ("S51".into(), Variant::String("s".repeat(51))),
            ]))
            .unwrap(),
        );
        assert_eq!(kept, ["A01"]);
        // The golden's payload folder: 17 + 37 * 27 bytes fit, a 38th
        // 27-byte entry doesn't.
        let payload: Vec<_> = std::iter::once(("A01".to_owned(), Variant::Float64(1.0)))
            .chain((1..=60).map(|n| (format!("A{n:02}longername"), Variant::Float64(n.into()))))
            .collect();
        assert_eq!(names(&trim(&blob(&payload)).unwrap()).len(), 38);
    }
}
