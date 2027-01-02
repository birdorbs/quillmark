//! The form widgets of a compiled [`LiveSession`](crate::session::LiveSession),
//! queried via [`widgets`](crate::session::LiveSession::widgets), and how one
//! sets a string, via [`fit`](crate::session::LiveSession::fit).
//!
//! A widget is a box a reader fills on the page. A
//! [`RenderedRegion`](crate::region::RenderedRegion) answers where a schema
//! field lands; a widget says what kind of box stands there, which a region
//! cannot: a box no schema field fills has no address to key a region on, and
//! a region for ink has no kind. A surface that edits on the page reads both.

use crate::path::DocPath;
use crate::region::plate_addr_to_doc_path;

/// One form widget of the current compile.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Widget {
    /// The schema address the widget binds. From a backend it is plate-space,
    /// as [`RenderedRegion::field`](crate::region::RenderedRegion) is, and
    /// [`widgets_to_doc_path`] rewrites it to a canonical [`DocPath`]. `None`
    /// on a widget no schema field fills, and on a [`vacant`](Self::vacant)
    /// one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// The card slot the widget binds, where the document holds no card to
    /// fill it: an address that does not exist yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vacant: Option<VacantSlot>,
    /// 0-based page index.
    pub page: usize,
    /// `[x0, y0, x1, y1]`, PDF points, bottom-left origin of the page as drawn,
    /// as [`RenderedRegion::rect`](crate::region::RenderedRegion).
    pub rect: [f32; 4],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    #[serde(flatten)]
    pub kind: WidgetKind,
}

/// What a widget is, with what only that kind carries.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WidgetKind {
    #[serde(rename_all = "camelCase")]
    Text {
        multiline: bool,
        /// The character cap a filler is held to, in UTF-16 units.
        #[serde(skip_serializing_if = "Option::is_none")]
        max_len: Option<u32>,
        face: Face,
    },
    Checkbox {
        checked: bool,
    },
    /// One box of a group answering one question.
    Radio {
        /// The value the field holds when this box is the one set.
        option: String,
        checked: bool,
    },
    Choice {
        options: Vec<String>,
        face: Face,
    },
    Signature,
}

/// The standard face a widget sets its value in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Face {
    Helvetica,
    Times,
    Courier,
}

/// A card slot a widget binds that no card of the document fills.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VacantSlot {
    /// The card kind the slot takes.
    pub card: String,
    /// Which card of that kind, 0-based among its kind.
    pub ordinal: usize,
    /// The address inside the card, in [`DocPath`] tail spelling: `from`,
    /// `lines[0]`.
    pub field: String,
}

/// How a widget's drawn appearance sets a string. Lengths are PDF points in the
/// widget's own box, its lower-left corner at the origin.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextFit {
    /// The size the text is drawn at, once any shrink to fit has run.
    pub size: f32,
    /// The left edge of the line that starts furthest left: of every line, where
    /// the box justifies left.
    pub x: f32,
    /// The first line's baseline.
    pub baseline: f32,
    /// The step from one baseline down to the next.
    pub leading: f32,
    /// The lines as drawn: where the appearance breaks the string, a character
    /// no form font draws as `?`, and a space a break falls on left
    /// out.
    pub lines: Vec<String>,
    /// Whether the box cuts some of the text off.
    pub overflows: bool,
}

/// Rewrite each widget's plate-space `field` to its [`DocPath`] string, and a
/// card slot the kind list cannot place to a [`VacantSlot`]. The one funnel a
/// binding hands widgets through, as
/// [`regions_to_doc_path`](crate::region::regions_to_doc_path) is for regions.
/// An address in neither grammar binds nothing a consumer can name, so the
/// widget crosses with no `field`.
pub fn widgets_to_doc_path(mut widgets: Vec<Widget>, card_kinds: &[Option<&str>]) -> Vec<Widget> {
    for widget in &mut widgets {
        let Some(addr) = widget.field.take() else {
            continue;
        };
        match plate_addr_to_doc_path(&addr, card_kinds) {
            Some(path) => widget.field = Some(path.to_string()),
            None => widget.vacant = vacant_slot(&addr),
        }
    }
    widgets
}

/// `$cards.<kind>.<ordinal>.<tail>` as the slot it names.
fn vacant_slot(addr: &str) -> Option<VacantSlot> {
    let mut parts = addr.strip_prefix("$cards.")?.splitn(3, '.');
    let card = parts.next()?;
    let ordinal: usize = parts.next()?.parse().ok()?;
    let tail = parts.next()?;
    // The tail resolves as it would in a card that exists, so it is spelled
    // through one: a card of this kind at index 0.
    let stand_in = plate_addr_to_doc_path(&format!("$cards.{card}.0.{tail}"), &[Some(card)])?;
    let head = DocPath::card(Some(card), 0).to_string();
    let field = stand_in
        .to_string()
        .strip_prefix(&head)?
        .strip_prefix('.')?
        .to_string();
    Some(VacantSlot {
        card: card.to_string(),
        ordinal,
        field,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(field: &str) -> Widget {
        Widget {
            field: Some(field.to_string()),
            vacant: None,
            page: 0,
            rect: [0.0, 0.0, 10.0, 10.0],
            tooltip: None,
            kind: WidgetKind::Text {
                multiline: false,
                max_len: None,
                face: Face::Helvetica,
            },
        }
    }

    #[test]
    fn a_filled_slot_takes_its_doc_path_and_an_unfilled_one_is_vacant() {
        let widgets = vec![
            text("full_name"),
            text("$cards.indorsement.0.from"),
            text("$cards.indorsement.1.lines.0"),
        ];
        let out = widgets_to_doc_path(widgets, &[Some("note"), Some("indorsement")]);
        assert_eq!(out[0].field.as_deref(), Some("document.full_name"));
        assert_eq!(out[1].field.as_deref(), Some("cards.indorsement[1].from"));
        assert_eq!(out[2].field, None);
        assert_eq!(
            out[2].vacant,
            Some(VacantSlot {
                card: "indorsement".into(),
                ordinal: 1,
                field: "lines[0]".into(),
            })
        );
    }

    #[test]
    fn a_widget_crosses_flat_with_its_kind_as_the_tag() {
        let mut widget = text("document.full_name");
        widget.kind = WidgetKind::Radio {
            option: "red".into(),
            checked: true,
        };
        let json = serde_json::to_value(&widget).unwrap();
        assert_eq!(json["kind"], "radio");
        assert_eq!(json["option"], "red");
        assert_eq!(json["checked"], true);
        assert!(json.get("vacant").is_none());
    }
}
