use quillmark_core::Content;
use quillmark_core::document::{Card, CardWire, Document, PayloadItemWire, Target};
use quillmark_core::quill::Quill;
use serde_json::Value;

/// A document of `quill` holding `data`: each key a field, but for `$title`,
/// `$body` and `$bibliography`, the slots, and `$cards`, each card naming its
/// `$kind`. A title or body is Content-JSON. Panics on what `quill` does not
/// declare, which no plate holds.
pub fn document(quill: &Quill, data: &Value) -> Document {
    let map = data.as_object().expect("the data is a mapping");
    let mut doc = quill.empty_document();
    for (key, value) in map {
        let slot = match key.as_str() {
            "$title" => Target::Title,
            "$body" => Target::Body,
            "$bibliography" => {
                doc.set_bibliography(value.as_str(), None)
                    .expect("a bibliography");
                continue;
            }
            "$cards" => continue,
            name => {
                doc.unchecked()
                    .store_field(None, name, value.clone())
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                continue;
            }
        };
        let content = Content::from_value(value).expect("a slot holds Content-JSON");
        let _ = doc
            .document_card_mut()
            .replace(slot, &content, None)
            .expect("the slot takes the content");
    }
    for data in data["$cards"].as_array().into_iter().flatten() {
        doc.unchecked()
            .insert_card(None, card(data))
            .expect("the document takes the card");
    }
    let unclaimed: Vec<_> = quill
        .validate(&doc)
        .into_iter()
        .filter_map(|d| d.code.zip(d.path))
        .filter(|(code, _)| code.contains("unknown") || code.contains("disabled"))
        .collect();
    assert!(unclaimed.is_empty(), "undeclared: {unclaimed:?}");
    doc
}

fn card(data: &Value) -> Card {
    let text = |key: &str| data[key].as_str().map(str::to_string);
    let mut wire = CardWire::new(
        text("$kind").expect("a card names its kind"),
        data["$body"].clone(),
    );
    wire.title = data.get("$title").cloned();
    wire.label = text("$label");
    wire.payload_items = data
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| !key.starts_with('$'))
        .map(|(key, value)| PayloadItemWire::Field {
            key: key.clone(),
            value: value.clone(),
        })
        .collect();
    Card::try_from(wire).expect("a card")
}
