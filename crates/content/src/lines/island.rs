//! The line form's readers of an island's props, by
//! [`Island::island_type`](crate::lines::model::Island::island_type).

use crate::lines::model::Mark;
use crate::model::IslandType;
use serde_json::Value;

impl IslandType {
    /// This type's `(text, marks)` cells: the set that participates in mark
    /// normalization and cell-mark validation. Empty for a type with no cell
    /// model.
    pub fn cell_marks(&self, props: &Value) -> Vec<(String, Vec<Mark>)> {
        match self {
            Self::Table => crate::lines::serial::table_cells(props),
            Self::Footnote => vec![crate::lines::serial::parse_cell(props)],
            Self::Ext(_) => ext_cells(props)
                .map(crate::lines::serial::parse_cell)
                .collect(),
            Self::Image | Self::Math | Self::Ref => Vec::new(),
        }
    }

    /// Refuse a cell mark whose `type` is outside the mark vocabulary. The
    /// decoder's arm of [`cell_marks`](Self::cell_marks): those read leniently,
    /// so this is the one place the row can be refused rather than silently
    /// re-encoded without the mark.
    pub fn reject_unknown_cell_mark(
        &self,
        props: &Value,
    ) -> Result<(), crate::lines::serial::ParseError> {
        match self {
            Self::Table => crate::lines::serial::reject_unknown_cell_mark_name(
                crate::lines::serial::table_cell_values(props),
            ),
            Self::Footnote => crate::lines::serial::reject_unknown_cell_mark_name([props]),
            Self::Ext(_) => crate::lines::serial::reject_unknown_cell_mark_name(ext_cells(props)),
            Self::Image | Self::Math | Self::Ref => Ok(()),
        }
    }

    /// Repair this type's props to canonical shape in place; a no-op for a type
    /// with no shape invariants.
    pub fn normalize_props(&self, props: &mut Value) {
        match self {
            Self::Table => crate::lines::serial::normalize_table_props(props),
            Self::Footnote => crate::lines::serial::normalize_note_props(props),
            Self::Math => crate::model::normalize_math_props(props),
            Self::Image | Self::Ref | Self::Ext(_) => {}
        }
    }
}

/// An [`Ext`](IslandType::Ext) island's cells, in slot id order.
fn ext_cells(props: &Value) -> impl Iterator<Item = &Value> {
    props
        .get("slots")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|cells| cells.values())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An island op's props are untyped at the wire, so a scalar where an array
    /// belongs reaches the mint, which answers with one column count across
    /// `header`, `aligns` and every row, and is a fixed point on what it wrote.
    #[test]
    fn normalize_props_settles_every_props_shape_on_one_column_count() {
        for props in [
            serde_json::json!({"header": ["h"], "aligns": "bogus", "rows": [["a"]]}),
            serde_json::json!({"header": "bogus", "aligns": ["left"], "rows": [["a"]]}),
            serde_json::json!({"header": ["h"], "aligns": ["left"], "rows": ["bogus"]}),
            serde_json::json!({"header": ["h"], "aligns": 7, "rows": [[], null]}),
        ] {
            let mut props = props;
            IslandType::Table.normalize_props(&mut props);

            let len = |k: &str| props[k].as_array().expect("an array").len();
            let cols = len("header");
            assert_eq!(len("aligns"), cols, "aligns off the column count: {props}");
            for row in props["rows"].as_array().expect("an array") {
                let width = row.as_array().expect("an array").len();
                assert_eq!(width, cols, "row off the column count: {props}");
            }

            let once = props.clone();
            IslandType::Table.normalize_props(&mut props);
            assert_eq!(props, once, "normalize_props is not a fixed point");
        }
    }

    /// `head: 0` carries `headless: true` beside it, the key a 0.130 reader
    /// draws no header row by, and a stored `headless: true` settles to
    /// `head: 0` where `head` holds no whole number.
    #[test]
    fn headless_rides_beside_no_header_row() {
        use serde_json::json;
        let cases = [
            (json!({"headless": true}), (json!(0), json!(true))),
            (json!({"head": 0}), (json!(0), json!(true))),
            (
                json!({"headless": true, "head": 2}),
                (json!(2), Value::Null),
            ),
            (json!({"headless": "yes"}), (Value::Null, json!("yes"))),
        ];
        for (keys, (head, headless)) in cases {
            let mut props = json!({"header": ["a"], "rows": [["1"], ["2"]]});
            props
                .as_object_mut()
                .unwrap()
                .extend(keys.as_object().unwrap().clone());
            IslandType::Table.normalize_props(&mut props);
            let got = (
                props.get("head").cloned().unwrap_or(Value::Null),
                props.get("headless").cloned().unwrap_or(Value::Null),
            );
            assert_eq!(got, (head.clone(), headless.clone()), "{keys}");
            let once = props.clone();
            IslandType::Table.normalize_props(&mut props);
            assert_eq!(props, once, "{keys} is not a fixed point");
        }
    }
}
