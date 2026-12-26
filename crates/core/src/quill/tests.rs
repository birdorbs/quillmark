mod authoring_tests;
mod example_tests;
mod matrix_tests;
mod optional_tests;
mod package_meta_tests;
mod properties;
mod range_tests;
mod requires_tests;
mod today_tests;
mod variant_tests;
mod yaml_schema_tests;

use super::*;
use crate::{
    document::Document,
    error::{Diagnostic, Severity},
    value::QuillValue,
};
use std::collections::HashMap;

/// The minimal `Quill.yaml` a load needs, with `name` spelled in.
fn manifest(name: &str) -> Vec<u8> {
    format!(
        "quill:\n  name: {name}\n  version: \"1.0.0\"\n  backend: typst\n  description: {name}\n"
    )
    .into_bytes()
}

/// A quill tree from `(path, contents)` pairs. A path nests on `/`, and one
/// ending in `/` is an empty directory. Core is filesystem-agnostic, so every
/// load here is a tree; path loading lives in `quillmark::quill_from_path` and
/// is tested beside it.
fn tree(entries: &[(&str, &[u8])]) -> FileTreeNode {
    let mut root = FileTreeNode::Directory {
        files: HashMap::new(),
    };
    for &(path, contents) in entries {
        let node = match path.ends_with('/') {
            true => FileTreeNode::Directory {
                files: HashMap::new(),
            },
            false => FileTreeNode::File {
                contents: contents.to_vec(),
            },
        };
        root.insert(path.trim_end_matches('/'), node)
            .expect("insert");
    }
    root
}

fn quill_from(entries: &[(&str, &[u8])]) -> Quill {
    Quill::from_tree(tree(entries)).expect("load quill")
}

/// `sections` under the four required `quill:` keys. Only a test *about* the
/// header spells its own.
fn with_header(sections: &str) -> String {
    format!(
        "quill:\n  name: q\n  version: \"1.0.0\"\n  backend: typst\n  description: q\n{sections}"
    )
}

/// The codes `diags` carry, in order.
fn codes(diags: &[Diagnostic]) -> Vec<&str> {
    diags.iter().filter_map(|d| d.code.as_deref()).collect()
}

/// A config from `sections`, with the load's advisory warnings dropped.
fn config_with_sections(sections: &str) -> Result<QuillConfig, Vec<Diagnostic>> {
    QuillConfig::from_yaml_with_warnings(&with_header(sections)).map(|(c, _)| c)
}

/// `card`, the keys of one card at a two-space indent, as the `schema:`
/// block's `main`.
fn main_section(card: &str) -> String {
    let card: String = card.lines().map(|line| format!("  {line}\n")).collect();
    format!("schema:\n  main:\n{card}")
}

/// A config declaring one `main` field, the shape most parse tests want.
fn quill_with_field(field_yaml: &str) -> Result<QuillConfig, Vec<Diagnostic>> {
    config_with_sections(&main_section(&format!("  fields:\n{field_yaml}")))
}

/// Each diagnostic `quill` reports over `document`, as its code and path.
fn codes_of(quill: &Quill, document: &Document) -> Vec<(String, String)> {
    quill
        .validate(document)
        .into_iter()
        .map(|d| (d.code.unwrap_or_default(), d.path.unwrap_or_default()))
        .collect()
}

#[test]
fn a_tree_loads_without_what_quill_exclude_leaves_out() {
    let yaml = with_header("  exclude: [\"*.pdf\", \"drafts/\"]\n");
    let quill = quill_from(&[
        ("Quill.yaml", yaml.as_bytes()),
        ("plate.typ", b"plate"),
        ("paper.pdf", b"render"),
        ("drafts/old.typ", b"old"),
        ("out/paper.docx", b"render"),
        ("assets/logo.svg", b"svg"),
    ]);
    let mut paths: Vec<String> = quill.to_tree().into_iter().map(|(path, _)| path).collect();
    paths.sort();
    assert_eq!(paths, ["Quill.yaml", "assets/logo.svg", "plate.typ"]);

    let refused = Quill::from_tree(tree(&[(
        "Quill.yaml",
        with_header("  exclude: \"*.pdf\"\n").as_bytes(),
    )]))
    .unwrap_err();
    assert_eq!(codes(&refused), ["quill::invalid_exclude"]);
}

/// The advisory channel reaches whoever holds the quill. `from_tree` is the
/// door every binding takes, and a warning that only the loader's return value
/// carried was a warning no binding host could ever read.
#[test]
fn a_config_warning_rides_the_loaded_quill() {
    let quill = quill_from(&[(
        "Quill.yaml",
        br#"quill: { name: warn, version: "1.0.0", backend: typst, description: w }
schema:
  main:
    fields:
      title: { type: text }
  skills:
    fields:
      items: { type: array, items: { type: text } }
"#,
    )]);

    assert_eq!(
        quill
            .warnings()
            .iter()
            .filter_map(|d| d.code.as_deref())
            .collect::<Vec<_>>(),
        ["quill::bodiless_card_kind"]
    );
}

/// An empty directory is a tree the flat form cannot carry, so it is the one
/// shape the round trip has to state.
#[test]
fn test_to_tree_round_trips_from_tree() {
    let yaml = manifest("roundtrip");
    let asset = b"\x00\x01\x02 binary asset";
    let quill = quill_from(&[
        ("Quill.yaml", &yaml),
        ("plate.typ", b"= Plate"),
        ("assets/logo.bin", asset),
        ("empty/", b""),
    ]);

    let flat = quill.to_tree();
    assert_eq!(
        flat,
        vec![
            ("Quill.yaml".to_string(), yaml),
            ("assets/logo.bin".to_string(), asset.to_vec()),
            ("plate.typ".to_string(), b"= Plate".to_vec()),
        ]
    );

    let mut rebuilt_root = FileTreeNode::Directory {
        files: HashMap::new(),
    };
    for (path, contents) in flat {
        rebuilt_root
            .insert(&path, FileTreeNode::File { contents })
            .unwrap();
    }
    let rebuilt = Quill::from_tree(rebuilt_root).unwrap();
    assert_eq!(rebuilt.name(), quill.name());
    assert_eq!(rebuilt.to_tree(), quill.to_tree());
}

/// `MAJOR.MINOR` is a selector's spelling, never a quill's version, and an
/// unquoted `1.10` is a YAML number.
#[test]
fn a_quill_version_is_major_minor_patch() {
    let load = |version: &str| {
        QuillConfig::from_yaml_with_warnings(&format!(
            "quill:\n  name: q\n  version: {version}\n  backend: typst\n  description: q\n"
        ))
    };
    for version in ["1.10.0", "\"1.10.0\""] {
        assert_eq!(load(version).expect(version).0.version, "1.10.0");
    }
    for version in [
        "\"1.2\"",
        "1.10",
        "\"1.2.x\"",
        "\"1.2.3.4\"",
        "\"\"",
        "!!float 1.10",
        "1.1e1",
    ] {
        let errors = load(version).expect_err(version);
        assert!(
            has_code(&errors, "quill::invalid_version"),
            "{version}: {errors:?}"
        );
    }
}

/// The top-level `main:`, `card_kinds:` and `fields:` sections are no sections
/// of a quill, and each is named with where its content goes.
#[test]
fn the_top_level_card_sections_are_refused_by_name() {
    for (section, moved) in [
        ("main:\n  fields: {}\n", "`schema.main`"),
        ("card_kinds:\n  note: {}\n", "`schema.<kind>`"),
        ("fields:\n  author: { type: text }\n", "schema.main"),
    ] {
        let errors =
            config_with_sections(&format!("schema:\n  main: {{}}\n{section}")).unwrap_err();
        assert_eq!(codes(&errors), ["quill::unknown_section"], "{section}");
        assert!(
            errors[0]
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains(moved)),
            "{errors:?}"
        );
    }
}

/// A kind may be named `label`, and a string under that name is the main card's
/// label written one level too high.
#[test]
fn a_kind_named_label_is_a_kind_and_a_string_is_a_misplaced_label() {
    let load = |label: &str| {
        QuillConfig::from_yaml_with_warnings(&with_header(&format!(
            "schema:\n  main: {{ fields: {{}} }}\n  label: {label}\n"
        )))
    };
    let (config, warnings) = load("{ fields: {}, body: { description: b } }").unwrap();
    assert_eq!(warnings, []);
    assert!(config.card_kind("label").is_some());
    let errors = load("Paper").unwrap_err();
    assert_eq!(codes(&errors), ["quill::invalid_card_name"]);
}

/// snake_case is the one identifier grammar, whatever declares the name.
#[test]
fn test_quill_config_rejects_non_snake_case_identifiers() {
    for (yaml, code) in [
        (
            "quill:\n  name: BadQuill\n  version: \"1.0.0\"\n  backend: typst\n  description: q\n"
                .to_string(),
            "quill::invalid_name",
        ),
        (
            with_header("schema:\n  BadCard:\n    fields:\n      title: { type: text }\n"),
            "quill::invalid_card_name",
        ),
        // A card's key written one level too high, `main:` left out.
        (
            with_header("schema:\n  fields:\n    title: { type: text }\n"),
            "quill::invalid_card_name",
        ),
        (
            with_header("schema:\n  main:\n    fields:\n      BadField: { type: text }\n"),
            "quill::invalid_field_name",
        ),
        (
            with_header("schema:\n  profile:\n    fields:\n      DisplayName: { type: text }\n"),
            "quill::invalid_field_name",
        ),
        // A key at any depth, since an address joins them all with `.`.
        (
            with_header(
                "schema:\n  main:\n    fields:\n      o: { type: object, properties: { a.b: { type: text } } }\n",
            ),
            "quill::invalid_field_name",
        ),
        (
            with_header(
                "schema:\n  main:\n    fields:\n      m: { type: matrix, members: { a: A }, properties: { $path: { type: text } } }\n",
            ),
            "quill::invalid_field_name",
        ),
    ] {
        let errs = QuillConfig::from_yaml_with_warnings(&yaml).expect_err(code);
        assert!(has_code(&errs, code), "{code}: {errs:?}");
    }
    assert!(
        QuillConfig::from_yaml(&with_header(
            "schema:\n  _private_card:\n    fields:\n      title: { type: text }\n"
        ))
        .is_ok()
    );
}

/// An id is one snake_case word no section of the file already has, and one no
/// build renders still loads.
#[test]
fn a_backend_id_is_a_word_no_section_has() {
    let load = |id: &str| {
        QuillConfig::from_yaml_with_warnings(&format!(
            "quill:\n  name: q\n  version: \"1.0.0\"\n  backend: \"{id}\"\n  description: q\n"
        ))
    };
    for (id, fixed) in [
        ("Typst", Some("typst")),
        ("typst ", Some("typst")),
        ("birdorbs/slides", None),
        ("x-slides", None),
        ("", None),
        ("schema", None),
        ("main", None),
    ] {
        let errors = load(id).expect_err(id);
        assert_eq!(codes(&errors), ["quill::invalid_backend"], "{id:?}");
        if let Some(fixed) = fixed {
            let hint = errors[0].hint.as_deref().expect("a hint");
            assert!(
                hint.contains(&format!("backend: {fixed}")),
                "{id:?}: {hint}"
            );
        }
    }
    let (config, warnings) = load("slides_2").expect("loads");
    assert_eq!(config.backend, "slides_2");
    assert_eq!(codes(&warnings), [] as [&str; 0]);
}

/// Each malformed declaration under the code a host routes on.
#[test]
fn a_malformed_declaration_is_refused_by_code() {
    let header = |keys: &str| format!("quill:\n  version: \"1.0.0\"\n{keys}");
    for (yaml, code) in [
        ("fields: {}\n".to_string(), "missing_section"),
        (
            header("  backend: typst\n  description: d\n"),
            "missing_name",
        ),
        (header("  name: q\n  description: d\n"), "missing_backend"),
        (
            header("  name: q\n  backend: typst\n"),
            "missing_description",
        ),
        (
            header("  name: q\n  backend: typst\n  description: \" \"\n"),
            "empty_description",
        ),
    ] {
        let code = format!("quill::{code}");
        let errs = QuillConfig::from_yaml_with_warnings(&yaml).expect_err(&code);
        assert!(has_code(&errs, &code), "{code}: {errs:?}");
    }

    for (main, code) in [
        ("  ui: { bogus: 1 }\n", "invalid_ui"),
        ("  body: { bogus: 1 }\n", "invalid_body"),
        ("  title: \"{f}\"\n", "title_template"),
        ("  title: { bogus: 1 }\n", "invalid_title"),
        ("  label: Memo\n  title: Memo\n", "invalid_title"),
        ("  title: { default: 47 }\n", "richtext_default_import"),
        (
            "  title: { max: 3, default: abcd }\n",
            "default_over_length",
        ),
        ("  title: { default: }\n", "blank_key"),
        (
            "  title:\n  fields:\n    title: { type: text }\n",
            "reserved_field_name",
        ),
        (
            "  ui: { groups: [a] }\n  fields:\n    f: { type: text, ui: { group: b } }\n",
            "unknown_group",
        ),
        (
            "  fields:\n    f: { type: text, ui: { group: a } }\n",
            "implicit_group",
        ),
        ("  ui: { groups: [a, a] }\n", "duplicate_group"),
        ("  ui: { groups: [A] }\n", "invalid_group_id"),
        (
            "  fields:\n    body: { type: text }\n",
            "reserved_field_name",
        ),
        (
            "  fields:\n    f:\n      type: array\n      ui: { layout: table }\n      items:\n        \
             type: object\n        properties:\n          c: { type: array, items: { type: text } }\n",
            "table_column_not_leaf",
        ),
    ] {
        let code = format!("quill::{code}");
        let errs = config_with_sections(&main_section(main)).expect_err(&code);
        assert!(has_code(&errs, &code), "{code}: {errs:?}");
    }

    for (field, code) in [
        ("type: object", "object_missing_properties"),
        ("type: object, properties: {}", "object_empty_properties"),
        ("type: array", "array_missing_items"),
        (
            "type: array, properties: { a: { type: text } }",
            "array_properties_not_supported",
        ),
        (
            "type: array, items: { type: object, title: Row, properties: { a: { type: text } } }",
            "title_on_items",
        ),
        ("type: integer, default: 20.04", "default_type_mismatch"),
        ("type: boolean, default: yes", "default_type_mismatch"),
        ("type: enum, values: [a], default: c", "default_not_in_enum"),
        ("type: enum, values: [\"\", a]", "enum_blank_member"),
        (
            "type: richtext, shape: blocks, default: 47",
            "richtext_default_import",
        ),
        (
            "type: array, max: 1, default: [a, b], items: { type: text }",
            "default_over_max",
        ),
        ("type: text, max: 3, default: abcd", "default_over_length"),
        (
            "type: matrix, members: { a: A }, default: { a: { held: true } }, properties: { n: { type: text } }",
            "default_held_stored",
        ),
    ] {
        let code = format!("quill::{code}");
        let errs = quill_with_field(&format!("    f: {{ {field} }}\n")).expect_err(&code);
        assert!(has_code(&errs, &code), "{code}: {errs:?}");
    }

    quill_with_field("    f: { type: enum, values: [a], default: \"\" }\n")
        .expect("a blank default is the field's blank");

    let (_, warnings) = QuillConfig::from_yaml_with_warnings(&with_header(&main_section(
        "  fields:\n    o: { type: object, properties: { a: { type: text } } }\n    f: { type: text }\n",
    )))
    .unwrap();
    assert!(has_code(&warnings, "quill::field_after_object"));
}

/// A card schema is bounded by what one fields block carries.
#[test]
fn a_card_declaring_more_fields_than_a_block_carries_is_refused_at_load() {
    let max = crate::error::MAX_FIELD_COUNT;
    let yaml = |count: usize| {
        let fields: String = (0..count)
            .map(|i| format!("      f{i}: {{ type: text }}\n"))
            .collect();
        format!(
            "quill: {{ name: wide, version: \"1.0.0\", backend: typst, description: x }}\n\
             schema:\n  line_item:\n    fields:\n{fields}"
        )
    };

    let errors = QuillConfig::from_yaml_with_warnings(&yaml(max + 1)).unwrap_err();
    let diag = errors
        .iter()
        .find(|d| d.code.as_deref() == Some("quill::too_many_fields"))
        .unwrap_or_else(|| panic!("no field-count diagnostic in {errors:?}"));
    assert!(
        diag.message.contains("schema.line_item"),
        "the diagnostic names the card the author wrote: {}",
        diag.message
    );
    QuillConfig::from_yaml(&yaml(max)).expect("a card at the cap loads");
}

#[test]
fn legacy_groups_settle_in_registry_order() {
    let legacy = r#"
schema:
  main:
    ui:
      groups:
        addressing: {}
        unused: {}
        letterhead: { title: "Letterhead & Seal" }
        quals: {}
    fields:
      subject: { type: text, ui: { group: addressing } }
      letterhead_title: { type: text, ui: { group: letterhead } }
      memo_for: { type: text, ui: { group: addressing } }
      qualifications:
        type: object
        ui: { group: quals }
        properties:
          dco: { type: boolean }
      notes: { type: text }
"#;
    let (config, warnings) = QuillConfig::from_yaml_with_warnings(&with_header(legacy)).unwrap();
    let codes: Vec<String> = warnings.iter().filter_map(|d| d.code.clone()).collect();
    assert_eq!(codes, ["quill::deprecated_groups"]);

    let schema = config.schema();
    let keys =
        |v: &serde_json::Value| -> Vec<String> { v.as_object().unwrap().keys().cloned().collect() };
    let main = &schema["main"];
    assert_eq!(
        keys(&main["fields"]),
        [
            "notes",
            "subject",
            "memo_for",
            "letterhead_title",
            "qualifications"
        ]
    );
    assert_eq!(
        keys(&main["ui"]["groups"]),
        ["addressing", "letterhead", "quals"]
    );
    assert_eq!(
        main["ui"]["groups"]["letterhead"]["title"],
        "Letterhead & Seal"
    );
    assert_eq!(main["fields"]["memo_for"]["ui"]["group"], "addressing");
    assert!(
        main["fields"]["qualifications"]["ui"]
            .get("layout")
            .is_none(),
        "{main}"
    );
}

/// A plain scalar resolves by YAML 1.2.2's core schema, so `0012` is the
/// integer 12 and a `text` field holds `12`, and a `number` field refuses
/// `1_000`, which is text.
#[test]
fn a_plain_scalar_resolves_by_the_core_schema() {
    use serde_json::json;

    let quill = quill_from_yaml(&with_header(
        "schema:\n  main:\n    fields:\n      f: { type: text }\n      n: { type: number }\n      i: { type: integer }\n      rows:\n        type: array\n        items:\n          type: object\n          properties:\n            code: { type: text }\n            qty: { type: number }\n",
    ));
    let parse = |md: &str| {
        Document::parse(&format!("~~~yaml\n$quill: q@1.0\n{md}~~~\n"))
            .expect("parses")
            .document
    };
    let payload = |md: &str| {
        let mut doc = parse(md);
        let diags = quill.conform(&mut doc).expect("conforms");
        assert!(diags.is_empty(), "{md}: {diags:?}");
        quill.compile_data(&doc, test_date()).expect("renders")
    };

    let data = payload("f: 0012\nn: 1.50\ni: 0x1F\nrows:\n  - code: 0012\n    qty: 1.50\n");
    assert_eq!(data["f"]["text"], json!("12"));
    assert_eq!(data["n"], json!(1.5));
    assert_eq!(data["i"], json!(31));
    assert_eq!(data["rows"][0]["code"]["text"], json!("12"));
    assert_eq!(data["rows"][0]["qty"], json!(1.5));

    let mut doc = parse("n: 1_000\n");
    quill.conform(&mut doc).expect("conforms");
    assert!(
        quill.compile_data(&doc, test_date()).is_err(),
        "a number field refuses text the core schema holds no number"
    );
}

/// One field's coercion: `field_yaml` declares it as `f`, `value` is what a
/// document carries there. `Ok` is the coerced JSON; `Err` is the `(path,
/// target)` pair a refusal names, which is what a caller routes on.
fn coerce(
    field_yaml: &str,
    value: serde_json::Value,
) -> Result<serde_json::Value, (String, String)> {
    let config = quill_with_field(field_yaml).expect("the declaration loads");
    let mut payload = indexmap::IndexMap::new();
    payload.insert("f".to_string(), QuillValue::from_json(value));
    match config.coerce_payload(&payload) {
        Ok(coerced) => Ok(coerced
            .get("f")
            .expect("the field survives")
            .as_json()
            .clone()),
        Err(super::CoercionError::Uncoercible { path, target, .. }) => Err((path, target)),
    }
}

/// Coercion is by declared type: a scalar takes the type's canonical form, a
/// container coerces element- and property-wise, and a value no form admits
/// names the path and the target it failed at.
#[test]
fn a_document_value_coerces_by_declared_type_or_names_where_it_could_not() {
    use serde_json::json;

    const INTS: &str = "    f:\n      type: array\n      items: { type: integer }\n";
    const ROWS: &str = "    f:\n      type: array\n      items:\n        type: object\n        properties:\n          name: { type: text }\n          value: { type: number }\n          active: { type: boolean }\n";

    for (what, field, value, want) in [
        (
            "number",
            "    f: { type: number }\n",
            json!("42"),
            json!(42),
        ),
        (
            "boolean",
            "    f: { type: boolean }\n",
            json!("true"),
            json!(true),
        ),
        (
            "boolean from a float under machine epsilon",
            "    f: { type: boolean }\n",
            json!(1e-17),
            json!(true),
        ),
        (
            "date",
            "    f: { type: date }\n",
            json!("2026-04-13"),
            json!("2026-04-13"),
        ),
        (
            "datetime",
            "    f: { type: datetime }\n",
            json!("2026-04-13T20:00:00"),
            json!("2026-04-13T20:00:00"),
        ),
        // A bare scalar into text takes the type's canonical token.
        (
            "text from a bool",
            "    f: { type: text }\n",
            json!(true),
            text("true"),
        ),
        (
            "text from an integer",
            "    f: { type: text }\n",
            json!(47),
            text("47"),
        ),
        (
            "text from a float",
            "    f: { type: text }\n",
            json!(1.5),
            text("1.5"),
        ),
        ("a scalar array", INTS, json!(["1", "2"]), json!([1, 2])),
        (
            "a row's properties",
            ROWS,
            json!([{ "name": "Math", "value": "95", "active": "true" }]),
            json!([{ "name": text("Math"), "value": 95, "active": true }]),
        ),
    ] {
        assert_eq!(coerce(field, value), Ok(want), "{what}");
    }

    for (what, field, value, path, target) in [
        (
            "a decimal is not an integer",
            "    f: { type: integer }\n",
            json!("42.5"),
            "f",
            "integer",
        ),
        (
            "an unparseable datetime",
            "    f: { type: datetime }\n",
            json!("13-04-2026"),
            "f",
            "datetime",
        ),
        // The date grammar itself is `formats::parse_date`'s; what is here is
        // that coercion reaches it.
        (
            "a time component in a date",
            "    f: { type: date }\n",
            json!("2026-04-13T12:00"),
            "f",
            "date",
        ),
        // The element's own index, not the array's name.
        ("a bad element", INTS, json!([1, "nope"]), "f[1]", "integer"),
    ] {
        assert_eq!(
            coerce(field, value),
            Err((path.to_string(), target.to_string())),
            "{what}"
        );
    }
}

/// A backend's section holds only the keys its backend reads, and is a
/// mapping or empty: Typst reads `plate_file`, acroform nothing.
#[test]
fn a_backend_section_holds_only_the_keys_its_backend_reads() {
    let err = config_with_sections("typst:\n  plate_file: plate.typ\n  packages: []\n  pages: 2\n")
        .unwrap_err();
    let refused: Vec<_> = err
        .iter()
        .map(|d| {
            (
                d.code.as_deref(),
                d.args.get("key").and_then(|k| k.as_str()),
            )
        })
        .collect();
    assert_eq!(
        refused,
        [
            (Some("quill::unknown_backend_key"), Some("packages")),
            (Some("quill::unknown_backend_key"), Some("pages")),
        ]
    );
    assert!(
        err[0].hint.as_deref().unwrap_or("").contains("packages/"),
        "{:?}",
        err[0].hint
    );
    assert!(
        err[1].hint.as_deref().unwrap_or("").contains("plate_file"),
        "{:?}",
        err[1].hint
    );

    let acroform = "quill:\n  name: q\n  version: \"1.0.0\"\n  backend: acroform\n  description: q\n\
                    acroform:\n  plate_file: plate.typ\n";
    let err = QuillConfig::from_yaml_with_warnings(acroform).unwrap_err();
    let codes: Vec<_> = err.iter().map(|d| d.code.as_deref()).collect();
    assert_eq!(codes, [Some("quill::unknown_backend_key")]);

    for section in ["typst: plate.typ\n", "typst: [plate_file]\n"] {
        let err = config_with_sections(section).unwrap_err();
        let codes: Vec<_> = err.iter().map(|d| d.code.as_deref()).collect();
        assert_eq!(codes, [Some("quill::invalid_backend_section")], "{section}");
    }
    for section in ["typst:\n", "typst:\n  # plate_file: tpl/main.typ\n"] {
        let config = config_with_sections(section).expect(section);
        assert!(config.backend_config.is_empty(), "{section}");
    }
}

#[test]
fn test_multiple_errors_collected_in_one_pass() {
    let yaml_content = r#"
quill:
  name: BadName
  version: "1.0.0"
  backend: typst
  description: Multi-error test
  platefile: foo.typ

schema:
  main:
    fields:
      BadFieldName:
        type: text
      legit:
        description: Declares no type
"#;

    let err = QuillConfig::from_yaml_with_warnings(yaml_content).unwrap_err();
    let codes: Vec<&str> = err.iter().filter_map(|d| d.code.as_deref()).collect();
    for code in [
        "quill::invalid_name",
        "quill::unknown_key",
        "quill::invalid_field_name",
        "quill::field_parse_error",
    ] {
        assert!(codes.contains(&code), "missing {code}: {codes:?}");
    }
}

/// A one-line field at the render floor: one block imports to content for
/// both codecs; more is refused for `richtext`, and folds onto one line for
/// `text`, each break one space and the length kept.
#[test]
fn single_line_coercion_takes_one_block_and_folds_or_refuses_more() {
    for ty in ["richtext", "text"] {
        let field = format!("    f:\n      type: {ty}\n");
        assert!(coerce(&field, serde_json::json!("just one line")).is_ok_and(|v| v.is_object()));
    }
    assert_eq!(
        coerce(
            "    f:\n      type: richtext\n",
            serde_json::json!("one\n\ntwo")
        ),
        Err(("f".to_string(), "richtext(single_line)".to_string()))
    );
    let folded = |value: &str| {
        let coerced =
            coerce("    f:\n      type: text\n", serde_json::json!(value)).expect("folds");
        let content = quillmark_content::model::Content::from_value_lenient(&coerced)
            .expect("content")
            .content;
        assert!(content.is_inline(), "{value:?}");
        quillmark_content::view::plaintext(&content)
    };
    assert_eq!(folded("one\n\ntwo"), "one two");
    assert_eq!(folded("\none \ntwo\n"), " one  two");
}

/// A text string imports verbatim, and a mark-bearing wire content is
/// refused rather than stripped.
#[test]
fn text_coercion_imports_verbatim_and_refuses_marks() {
    const FIELD: &str = "    f:\n      type: text\n      shape: lines\n";
    let value = coerce(FIELD, serde_json::json!("*not bold* text")).expect("text coerces");
    let rt = quillmark_content::model::Content::from_value_lenient(&value)
        .unwrap()
        .content;
    assert!(rt.marks.is_empty(), "no marks: delimiters stayed literal");
    assert_eq!(quillmark_content::view::plaintext(&rt), "*not bold* text");

    let marked = quillmark_content::markdown::from_markdown("a **bold** word")
        .unwrap()
        .content;
    assert_eq!(
        coerce(FIELD, marked.to_value()),
        Err(("f".to_string(), "text".to_string()))
    );
}

#[test]
fn an_enum_value_outside_its_domain_is_refused_and_a_case_slip_hints_the_member() {
    let config = quill_with_field("    color:\n      type: enum\n      values: [red, blue]\n")
        .expect("loads");
    let validate = |value: &str| {
        super::validation::validate_field(
            config.main.fields.get("color").unwrap(),
            &QuillValue::from_json(serde_json::json!(value)),
            &crate::path::DocPath::main().field("color"),
        )
    };
    assert!(validate("red").is_empty());
    for value in ["green", "Red"] {
        let errs = validate(value);
        let codes: Vec<&str> = errs.iter().map(|e| e.code()).collect();
        assert_eq!(codes, ["validation::enum_violation"], "{value}");
    }
    let hint = validate("Red")[0]
        .hint()
        .expect("a case-only miss carries a hint");
    assert!(hint.contains("`red`"), "got: {hint}");
}

/// `label:` names a kind and `title:` declares its title. A `title:` of text,
/// how a kind was named before `label:`, still names it and declares nothing.
#[test]
fn a_text_title_is_the_label_and_any_other_declares_the_title() {
    let load = |main: &str| config_with_sections(&main_section(main)).expect(main).main;

    let named = load("  title: Memo\n  fields:\n    title: { type: text }\n");
    assert_eq!(named.label.as_deref(), Some("Memo"));
    assert_eq!(named.title, None);
    let (_, warnings) =
        QuillConfig::from_yaml_with_warnings(&with_header(&main_section("  title: Memo\n")))
            .unwrap();
    assert_eq!(warnings, [], "a published quill's label loads silently");

    let bare = load("  label: Memo\n  title:\n");
    assert_eq!(bare.label.as_deref(), Some("Memo"));
    assert_eq!(bare.title, Some(TitleCardSchema::default()));

    let described = load("  title: { description: The subject., default: \"A *b*\", max: 9 }\n");
    let title = described.title.as_ref().expect("a declared title").field();
    assert_eq!(title.r#type, FieldType::RichText { shape: Shape::Line });
    assert!(title.default_content.is_some(), "the default is imported");
    assert_eq!(
        serde_json::to_value(&described).unwrap()["title"],
        serde_json::json!({ "description": "The subject.", "default": "A *b*", "max": 9 })
    );
}

/// A card is a part someone writes. The loader sees the proxy (no body), never
/// the fact (whether the kind interleaves), so it advises; and `main` keeps the
/// key unwarned, a form having no root prose.
#[test]
fn a_bodiless_card_kind_warns_and_a_bodiless_main_does_not() {
    let (_, warnings) = QuillConfig::from_yaml_with_warnings(&with_header(
        r#"schema:
  main:
    fields:
      title: { type: text }
  itinerary:
    fields:
      leg: { type: text }
  note:
    body:
    fields:
      text: { type: text }
"#,
    ))
    .expect("a bodiless card kind still loads");

    let bodiless: Vec<&Diagnostic> = warnings
        .iter()
        .filter(|d| d.code.as_deref() == Some("quill::bodiless_card_kind"))
        .collect();
    assert_eq!(bodiless.len(), 1, "one kind, one warning: {warnings:?}");
    assert_eq!(bodiless[0].severity, Severity::Warning);
    assert!(bodiless[0].message.contains("itinerary"));
    assert!(
        bodiless[0]
            .hint
            .as_deref()
            .is_some_and(|h| h.contains("array")),
        "the hint points at the row shape: {:?}",
        bodiless[0].hint
    );
}

/// The record limit, never a gate: a text value past its `max:` renders and
/// warns at its own path, a capped element of an array included. The count is
/// the floor's: richtext less its markup, an unquoted number as its text, a
/// one-line text less its trailing spaces, and a character outside the BMP as
/// one.
#[test]
fn an_over_long_text_warns_at_its_own_path() {
    let quill = quill_from_yaml(&with_header(
        r#"schema:
  main:
    fields:
      citation: { type: richtext, shape: blocks, max: 10 }
      ssn: { type: text, max: 4 }
      zip: { type: text, max: 5 }
      code: { type: text, max: 3 }
      statements:
        type: array
        max: 4
        items: { type: text, max: 3 }
"#,
    ));
    let doc = Document::parse(
        "~~~\n$quill: q@1.0\ncitation: \"**Exactly** a\"\nssn: \"\u{1F600}abcd\"\n\
         zip: 1234567\ncode: \"abc   \"\nstatements: [abc, abcd]\n~~~\n",
    )
    .expect("parses")
    .document;

    let found: Vec<(String, serde_json::Value)> = quill
        .validate(&doc)
        .into_iter()
        .filter(|d| d.code.as_deref() == Some("validation::over_length"))
        .map(|d| {
            assert_eq!(d.severity, Severity::Warning, "a cap never gates render");
            (d.path.unwrap_or_default(), d.args["actual"].clone())
        })
        .collect();
    assert_eq!(
        found,
        [
            ("main.ssn".to_string(), serde_json::json!(5)),
            ("main.zip".to_string(), serde_json::json!(7)),
            ("main.statements[1]".to_string(), serde_json::json!(4)),
        ],
        "`Exactly a` is 9 characters and `abc   ` renders as 3"
    );
    assert!(
        quill.compile_data(&doc, test_date()).is_ok(),
        "an over-long document still renders"
    );
}

/// A stored line break in a one-line `text` renders folded and warns, at a top
/// field and an array element alike; conform warns and leaves the stored
/// value as authored.
#[test]
fn a_stored_line_break_in_one_line_text_renders_folded_and_stays_stored() {
    let quill = quill_from_yaml(&with_header(
        "schema:\n  main:\n    fields:\n      address: { type: text }\n      cc:\n        type: array\n        items: { type: text }\n",
    ));
    let mut doc = Document::parse(
        "~~~yaml\n$quill: q@1.0\naddress: \"123 ABW/CC\\n100 Main St\"\ncc: [\"a\\nb\"]\n~~~\n",
    )
    .expect("parses")
    .document;

    let plate = quill.compile_data(&doc, test_date()).expect("renders");
    assert_eq!(plate["address"]["text"], "123 ABW/CC 100 Main St");
    assert_eq!(plate["cc"][0]["text"], "a b");

    let folded: Vec<(Severity, Option<String>)> = quill
        .validate(&doc)
        .into_iter()
        .filter(|d| d.code.as_deref() == Some("validation::line_break_folded"))
        .map(|d| (d.severity, d.path))
        .collect();
    assert_eq!(
        folded,
        [
            (Severity::Warning, Some("main.address".to_string())),
            (Severity::Warning, Some("main.cc[0]".to_string())),
        ]
    );

    let conformed = quill.conform(&mut doc).expect("conforms");
    assert!(has_code(&conformed, "conform::field_not_single_line"));
    assert_eq!(
        doc.main().payload().get("address").and_then(|v| v.as_str()),
        Some("123 ABW/CC\n100 Main St")
    );
}

/// The obligation family, never a gate: an over-filled document renders, with
/// the plate's own rule for the surplus. The cap is per declaration, so a
/// nested array is capped by its own.
#[test]
fn an_over_filled_array_warns_at_its_own_path() {
    let quill = quill_from_yaml(&with_header(
        r#"schema:
  main:
    fields:
      rows:
        type: array
        max: 2
        items:
          type: object
          properties:
            tags:
              type: array
              max: 1
              items: { type: text }
"#,
    ));
    let doc = Document::parse(
        "~~~yaml\n$quill: q@1.0\nrows:\n  - tags: [a, b]\n  - tags: [a]\n  - tags: [a]\n~~~\n",
    )
    .expect("parses")
    .document;

    let found: Vec<(String, String)> = quill
        .validate(&doc)
        .into_iter()
        .filter(|d| d.code.as_deref() == Some("validation::cardinality"))
        .map(|d| {
            assert_eq!(d.severity, Severity::Warning, "a cap never gates render");
            (d.path.unwrap_or_default(), format!("{:?}", d.args))
        })
        .collect();

    assert_eq!(
        found.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(),
        ["main.rows", "main.rows[0].tags"],
        "the outer cap and the inner one each report at their own path"
    );
    assert!(found[0].1.contains("\"max\"") && found[0].1.contains("\"actual\""));
    assert!(
        quill.compile_data(&doc, test_date()).is_ok(),
        "an over-filled document still renders"
    );
}

/// An acroform quill prints into a fixed set of boxes, so it declares nothing a
/// box's typed text cannot hold: no card kind, no body, no prose or time of day, and
/// no list of anything but one-line text. A list of records is typed a cell at a
/// time.
#[test]
fn an_acroform_quill_declares_only_what_a_box_types() {
    let acroform = |schema: &str| {
        format!(
            "quill:\n  name: q\n  version: \"1.0.0\"\n  backend: acroform\n  description: q\n\
             schema:\n{schema}"
        )
    };
    let refused = |schema: &str| {
        QuillConfig::from_yaml_with_warnings(&acroform(schema))
            .err()
            .map(|diags| {
                codes(&diags)
                    .iter()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    for (schema, code) in [
        (
            "  main:\n    fields:\n      a: { type: text }\n  note:\n    fields:\n      b: { type: text }\n",
            "quill::card_kinds_unsupported",
        ),
        (
            "  main:\n    body: {}\n    fields:\n      a: { type: text }\n",
            "quill::body_unsupported",
        ),
        (
            "  main:\n    title:\n    fields:\n      a: { type: text }\n",
            "quill::title_unsupported",
        ),
        (
            "  main:\n    fields:\n      a: { type: richtext }\n",
            "quill::untypable_field",
        ),
        (
            "  main:\n    fields:\n      a: { type: datetime }\n",
            "quill::untypable_field",
        ),
        (
            "  main:\n    fields:\n      a: { type: array, items: { type: number } }\n",
            "quill::untypable_field",
        ),
        (
            "  main:\n    fields:\n      a: { type: array, items: { type: text, shape: lines } }\n",
            "quill::untypable_field",
        ),
        (
            "  main:\n    fields:\n      a:\n        type: array\n        items:\n          type: object\n          properties:\n            when: { type: datetime }\n",
            "quill::untypable_field",
        ),
    ] {
        assert!(
            refused(schema).iter().any(|c| c == code),
            "{code}:\n{schema}"
        );
    }
    let loads = "  main:\n    fields:\n      name: { type: text }\n      notes: { type: text, shape: lines }\n      \
                 when: { type: date }\n      count: { type: integer }\n      lines: { type: array, items: { type: text } }\n      \
                 rows:\n        type: array\n        items:\n          type: object\n          properties:\n            org: { type: text }\n";
    assert!(
        QuillConfig::from_yaml_with_warnings(&acroform(loads)).is_ok(),
        "{:?}",
        refused(loads)
    );
}

const TITLES: &str = r#"
quill: { name: q, version: "1.0.0", backend: typst, description: d }
schema:
  main:
    title: { default: "Untitled *book*", max: 30 }
    fields: {}
  chapter:
    fields:
      title: { type: text, default: Untitled }
  part:
    fields:
      title: { type: richtext }
  note:
    fields: {}
"#;

/// A plate reads the title where its kind prints one: a described title as
/// `$title`, a declared `title` field as that field, and a kind of neither
/// sort carries none. A blank one prints the default, and `resolve` agrees.
#[test]
fn a_title_reaches_the_plate_where_its_kind_prints_one() {
    let quill = quill_from_yaml(TITLES);
    let compiled = |title: &str| {
        let card = |kind: &str| format!("# {kind} ::\n\n~~~yaml\n{title}\n~~~\n");
        let kinds = ["chapter", "part", "note", "stray"].map(card).join("\n");
        let doc = Document::parse(&format!("~~~yaml\n$quill: q@1.0\n{title}\n~~~\n\n{kinds}"))
            .unwrap()
            .document;
        let plate = quill.compile_data(&doc, test_date()).unwrap();
        let resolved = quill.resolve(&doc, test_date());
        assert_eq!(
            resolved.main.title.as_ref().unwrap().value.as_json(),
            &plate["$title"]
        );
        for (card, plate) in resolved
            .cards
            .iter()
            .zip(plate["$cards"].as_array().unwrap())
        {
            assert!(card.title.is_none() && plate.get("$title").is_none());
            let row = card.fields.iter().find(|row| row.name == "title");
            assert_eq!(row.map(|r| r.value.as_json()), plate.get("title"));
        }
        assert!(plate.get("title").is_none());
        plate
    };
    let text = |plate: &serde_json::Value| plate["text"].as_str().map(str::to_string);
    let marked = |plate: &serde_json::Value| plate.get("marks").is_some();

    let plate = compiled("title: The *Long* Night");
    let cards = &plate["$cards"];
    assert_eq!(text(&plate["$title"]).as_deref(), Some("The Long Night"));
    assert!(marked(&plate["$title"]));
    assert_eq!(
        text(&cards[0]["title"]).as_deref(),
        Some("The *Long* Night")
    );
    assert!(!marked(&cards[0]["title"]));
    assert!(marked(&cards[1]["title"]));
    assert!(cards[2].get("title").is_none() && cards[3].get("title").is_none());

    for blank in ["title: \"\"", "title:", "# none"] {
        let plate = compiled(blank);
        let cards = &plate["$cards"];
        assert_eq!(text(&plate["$title"]).as_deref(), Some("Untitled book"));
        assert_eq!(text(&cards[0]["title"]).as_deref(), Some("Untitled"));
        assert_eq!(text(&cards[1]["title"]).as_deref(), Some(""));
    }
}

/// A title is held to its `max:`, and one no kind prints that is no line of
/// text is reported, since nothing else would name it.
#[test]
fn a_title_a_kind_cannot_use_warns() {
    let quill = quill_from_yaml(TITLES);
    let codes = |source: &str| -> Vec<(Option<String>, Option<String>)> {
        let doc = Document::parse(source).unwrap().document;
        let diags = quill.validate(&doc);
        diags.into_iter().map(|d| (d.code, d.path)).collect()
    };
    let one = |code: &str, path: &str| vec![(Some(code.to_string()), Some(path.to_string()))];
    assert_eq!(
        codes("# A title of more than thirty characters\n\n~~~yaml\n$quill: q@1.0\n~~~\n"),
        one("validation::over_length", "main.title")
    );
    for title in ["[a]", "{a: 1}", "\"a\\n\\nb\"", "\"![x](y.png)\""] {
        let source =
            format!("~~~yaml\n$quill: q@1.0\n~~~\n\n# note ::\n\n~~~yaml\ntitle: {title}\n~~~\n");
        assert_eq!(
            codes(&source),
            one("validation::unknown_field", "cards.note[0].title"),
            "{title}"
        );
        let doc = quill.parse(&source).unwrap().document;
        assert!(quill.compile_data(&doc, test_date()).is_ok(), "{title}");
    }
    let object = quill_from_yaml(
        "quill: { name: q, version: \"1.0.0\", backend: typst, description: d }\n\
         schema: { main: { fields: { title: { type: object, properties: { a: { type: text } } } } } }\n",
    );
    let doc = object
        .parse("# T\n\n~~~yaml\n$quill: q@1.0\n~~~\n")
        .unwrap();
    let diags = object.validate(&doc.document);
    let codes = diags.iter().map(|d| (d.code.as_deref(), d.path.as_deref()));
    assert_eq!(
        codes.collect::<Vec<_>>(),
        [(Some("validation::type_mismatch"), Some("main.title"))]
    );

    let parsed = quill
        .parse("~~~yaml\n$quill: q@1.0\ntitle: \"a\\n\\nb\"\n~~~\n")
        .unwrap();
    let paths = parsed.warnings.iter().map(|w| w.path.as_deref());
    assert_eq!(paths.collect::<Vec<_>>(), [Some("main.title"); 2]);
}

/// A kind that says nothing of a title takes one with no warning, and a typed
/// write of `title` reaches it; a kind declaring a `title` field reads the
/// title as that field's type.
#[test]
fn a_title_fits_every_kind() {
    let quill = quill_from_yaml(
        r#"
quill: { name: q, version: "1.0.0", backend: typst, description: d }
schema:
  main:
    fields:
      title: { type: text }
  chapter:
    fields:
      speaker: { type: text }
"#,
    );
    let mut doc = Document::parse(
        "# The *Printer* Chronicles\n\n~~~yaml\n$quill: q@1.0\n~~~\n\n# chapter :: The *Long* Night\n",
    )
    .unwrap()
    .document;
    assert_eq!(quill.validate(&doc), []);
    let read = |doc: &Document, card: Option<usize>| {
        let reader = quill.reader(doc);
        let value = reader.at(card).unwrap().get("title").unwrap().unwrap();
        value.as_str().unwrap().to_string()
    };
    assert_eq!(read(&doc, None), "The Printer Chronicles");
    assert_eq!(read(&doc, Some(0)), "The *Long* Night");

    let mut writer = quill.writer(&mut doc);
    writer
        .set("title", serde_json::json!("Plain *stars*"))
        .unwrap();
    let mut card = writer.card(0).unwrap();
    card.set("title", serde_json::json!("The *Longest* Night"))
        .unwrap();
    assert!(card.set("title", serde_json::json!("one\n\ntwo")).is_err());
    assert_eq!(
        doc.main().title_markdown().as_deref(),
        Some(r"Plain \*stars\*")
    );
    assert_eq!(
        doc.cards()[0].title_markdown().as_deref(),
        Some("The *Longest* Night")
    );
}

/// A `text` field named `title` prints a string as written, wherever it came
/// from, and a title that holds formatting by its words: an equation as its
/// source.
#[test]
fn a_text_title_prints_a_string_as_written() {
    let quill = quill_from_yaml(TITLES);
    let blank = || Document::parse("~~~yaml\n$quill: q@1.0\n~~~\n\n# chapter ::\n");
    let print = |doc: &Document| {
        let plate = quill.compile_data(doc, test_date()).unwrap();
        let title = &plate["$cards"][0]["title"];
        assert!(title.get("marks").is_none() && title.get("islands").is_none());
        title["text"].as_str().unwrap().to_string()
    };
    let load = |mut row: serde_json::Value, title: serde_json::Value| {
        row["cards"][0]["title"] = title;
        Document::from_stored(&row.to_string()).unwrap().document
    };
    for literal in ["$E=mc^2$", "Vec<T>", "a *b* c", "2 \\* 3 [x](y)", "# one"] {
        let empty = blank().unwrap().document;
        let row = serde_json::to_value(&empty).unwrap();
        let mut stored = load(row, literal.into());
        assert_eq!(print(&stored), literal);
        assert_eq!(quill.conform(&mut stored).unwrap(), []);
        assert_eq!(print(&stored), literal);
        let writer = |doc: &mut Document, markdown: &str| {
            let _ = quill.writer(doc).revise_document(markdown).unwrap();
        };
        for _ in 0..3 {
            let markdown = stored.to_markdown();
            stored = quill.parse(&markdown).unwrap().document;
            assert_eq!(print(&stored), literal, "{markdown}");
        }
        let edited = "a *c* \\<d>";
        let held = stored.to_markdown();
        let spelled = held
            .lines()
            .find(|l| l.starts_with("# chapter ::"))
            .unwrap();
        writer(
            &mut stored,
            &held.replace(spelled, &format!("# chapter :: {edited}")),
        );
        assert_eq!(print(&stored), "a c <d>");

        let mut raw = empty.clone();
        raw.unchecked()
            .store_field(Some(0), "title", serde_json::json!(literal))
            .unwrap();
        assert_eq!(print(&raw), literal);

        let mut typed = empty.clone();
        let mut writer = quill.writer(&mut typed);
        writer.card(0).unwrap().set("title", literal).unwrap();
        assert_eq!(print(&typed), literal);

        let authored = serde_json::json!({
            "cards": [{"kind": "chapter", "fields": {"title": literal}}]
        });
        let parsed = quill.from_authoring(&authored).unwrap();
        assert_eq!(parsed.warnings, []);
        assert_eq!(print(&parsed.document), literal);
    }

    let formatted = quillmark_content::markdown::from_markdown_admitting(
        "The *energy* of $E=mc^2$",
        crate::quill::Shape::Line.admit(),
    )
    .unwrap()
    .content
    .to_value();
    let row = serde_json::to_value(blank().unwrap().document).unwrap();
    let mut doc = load(row, formatted.clone());
    assert_eq!(print(&doc), "The energy of $E=mc^2$");
    let held = doc.cards()[0].title();
    let mut writer = quill.writer(&mut doc);
    writer
        .card(0)
        .unwrap()
        .set("title", "The energy of $E=mc^2$")
        .unwrap();
    assert_eq!(
        doc.cards()[0].title(),
        held,
        "the words are the title's own"
    );
}

/// A document whose `chapter`, whose title is a `text` field, holds `title`.
fn chapter_titled(title: serde_json::Value) -> Document {
    let source = "~~~yaml\n$quill: q@1.0\n~~~\n\n# chapter ::\n\nText.\n";
    let blank = Document::parse(source).unwrap().document;
    let mut row = serde_json::to_value(blank).unwrap();
    row["cards"][0]["title"] = title;
    serde_json::from_value(row).unwrap()
}

/// A document revise that leaves an unread `text` title alone leaves it as it
/// was, whatever block its words would open as markdown.
#[test]
fn a_document_revise_leaves_an_unread_text_title_as_written() {
    let quill = quill_from_yaml(TITLES);
    for title in [
        "1. One",
        "# one",
        "- x",
        "> q",
        "$$x$$",
        "  indented",
        "a *b*",
    ] {
        let mut doc = chapter_titled(title.into());
        let edited = doc.to_markdown().replace("Text.", "Other text.");
        let _ = quill.writer(&mut doc).revise_document(&edited).unwrap();
        let read = quill.reader(&doc);
        let read = read.at(Some(0)).unwrap().get("title").unwrap().unwrap();
        assert_eq!(read.as_str(), Some(title));
    }
}

/// A `text` title that holds formatting is revised in its plain words: each
/// anchor holds where it was, one whose words go is reported, and the title's
/// own words change nothing.
#[test]
fn a_formatted_text_title_revises_in_its_words() {
    let quill = quill_from_yaml(TITLES);
    let mut title = quillmark_content::markdown::from_markdown("*Energy* $E=mc^2$ in stars")
        .unwrap()
        .content;
    let anchor = |id: &str, start, end| quillmark_content::model::Anchor {
        id: id.into(),
        start,
        end,
    };
    title.anchors = vec![anchor("head", 0, 6), anchor("tail", 12, 17)];
    title.validate().unwrap();
    let words = "Energy $E=mc^2$ in stars";
    let revise = |text: &str| {
        let mut doc = chapter_titled(title.to_value());
        let mut writer = quill.writer(&mut doc);
        let mut card = writer.card(0).unwrap();
        let receipt = card.revise("title", text, None).unwrap();
        assert_eq!(receipt.hash, card.hash_of("title").unwrap());
        (doc.cards()[0].title().unwrap(), receipt)
    };

    let (same, receipt) = revise(words);
    assert_eq!(same, title);
    assert!(receipt.applied.is_empty() && receipt.dropped_anchors.is_empty());

    let (edited, receipt) = revise("Energy $E=mc^2$ in old stars");
    assert_eq!(edited.text, "Energy $E=mc^2$ in old stars");
    let held = |c: &quillmark_content::model::Content| -> Vec<(String, String)> {
        let over = |a: &quillmark_content::model::Anchor| {
            let words = c.text.chars().skip(a.start).take(a.end - a.start);
            (a.id.clone(), words.collect())
        };
        c.anchors.iter().map(over).collect()
    };
    let pair = |id: &str, over: &str| (id.to_string(), over.to_string());
    assert_eq!(
        held(&edited),
        [pair("head", "Energy"), pair("tail", "stars")]
    );
    assert!(receipt.dropped_anchors.is_empty());

    let (cut, receipt) = revise("Energy $E=mc^2$");
    assert_eq!(held(&cut), [pair("head", "Energy")]);
    assert_eq!(receipt.dropped_anchors.len(), 1);
}

/// A title read as plain text stays so through a revise with no quill at hand
/// that keeps its words, so the hash stands.
#[test]
fn an_unbound_revise_keeps_a_plain_titles_codec() {
    let quill = quill_from_yaml(TITLES);
    let source = "~~~yaml\n$quill: q@1.0\n~~~\n\n# chapter :: Vec\\<T>\n\nText.\n";
    let mut doc = quill.parse(source).unwrap().document;
    let (held, markdown) = (doc.clone(), doc.to_markdown());
    let _ = doc.revise(&markdown).unwrap();
    assert_eq!(doc.cards()[0].title(), held.cards()[0].title());
    assert_eq!(doc.hash(), held.hash());
}

fn heading_levels(value: &serde_json::Value) -> Vec<u8> {
    use quillmark_content::model::{BlockKind, Content};
    let blocks = Content::from_value(value).unwrap().blocks.into_iter();
    let level = |kind| match kind {
        BlockKind::Heading { level, .. } => Some(level),
        _ => None,
    };
    blocks.filter_map(|block| level(block.kind)).collect()
}

/// A markdown string in a row older than `0.155.0` counts its headings from
/// `#`, as the engine that stored it did: read, printed and conformed, through
/// a save under the newest tag, until a write replaces it. A `text` string is
/// its own characters.
#[test]
fn an_older_rows_string_keeps_its_heading_levels() {
    use crate::document::{STORAGE_V0_154_0, STORAGE_V0_155_0};
    let quill = quill_from_yaml(
        r#"
quill: { name: q, version: "1.0.0", backend: typst, description: d }
schema:
  main:
    fields:
      intro: { type: richtext, shape: blocks }
      code: { type: text, shape: lines }
      parts: { type: array, items: { type: richtext, shape: blocks } }
  note:
    fields: { intro: { type: richtext, shape: blocks } }
"#,
    );
    let field = |key: &str, value: serde_json::Value| serde_json::json!({"type": "field", "key": key, "value": value});
    let body = serde_json::json!({"text": "", "blocks": [{"id": "b0", "kind": "para"}]});
    let row = |schema: &str| {
        serde_json::json!({
            "schema": schema,
            "main": {"payload": {"items": [
                {"type": "quill", "value": "q@1.0"},
                {"type": "seed", "value": {"note": {"$body": "## Seeded"}}},
                field("intro", "## Two\n\n### Three".into()),
                field("code", "## Two".into()),
                field("parts", serde_json::json!(["Two\n---", "# One\n\n## Two"])),
            ]}, "body": body},
        })
    };
    let check = |doc: &Document, intro: &[u8]| {
        let plate = quill.compile_data(doc, test_date()).unwrap();
        assert_eq!(heading_levels(&plate["intro"]), intro);
        assert_eq!(plate["code"]["text"], "## Two");
        plate["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(heading_levels)
            .collect::<Vec<_>>()
    };

    let older = Document::from_stored(&row(STORAGE_V0_154_0).to_string()).unwrap();
    let mut doc = older.document;
    assert_eq!(check(&doc, &[2, 3]), [vec![2], vec![1, 2]]);
    let seeded = doc.main().seed().unwrap()["note"]["$body"]
        .as_str()
        .unwrap();
    assert_eq!(seeded.trim_end(), "### Seeded");
    let read = quill.reader(&doc).get("intro").unwrap().unwrap();
    assert_eq!(read.as_str(), Some("### Two\n\n#### Three"));

    let saved = serde_json::to_value(&doc).unwrap();
    assert_eq!(saved["schema"], STORAGE_V0_155_0);
    doc = serde_json::from_value(saved).unwrap();
    assert_eq!(check(&doc, &[2, 3]), [vec![2], vec![1, 2]]);

    let mut revised = doc.clone();
    let edited = revised.to_markdown().replace("code: ", "# aside\ncode: ");
    let _ = revised.revise(&edited).unwrap();
    assert_eq!(check(&revised, &[2, 3]), [vec![2], vec![1, 2]]);
    let _ = quill.writer(&mut revised).revise_document(&edited).unwrap();
    assert_eq!(check(&revised, &[2, 3]), [vec![2], vec![1, 2]]);

    let mut conformed = doc.clone();
    assert_eq!(quill.conform(&mut conformed).unwrap(), []);
    assert_eq!(check(&conformed, &[2, 3]), [vec![2], vec![1, 2]]);
    let again = quill.parse(&conformed.to_markdown()).unwrap().document;
    assert_eq!(check(&again, &[2, 3]), [vec![2], vec![1, 2]]);

    let mut deep = row(STORAGE_V0_154_0);
    let items = deep["main"]["payload"]["items"].as_array_mut().unwrap();
    items[4]["value"] = serde_json::json!(["", "## Two\n\n###### Six"]);
    let mut deep: Document = serde_json::from_value(deep).unwrap();
    let told = quill.conform(&mut deep).unwrap();
    let told = told.iter().map(|d| (d.code.as_deref(), d.path.as_deref()));
    let dropped = (
        Some(crate::document::DROPPED_CONSTRUCT),
        Some("main.parts[1]"),
    );
    assert_eq!(told.collect::<Vec<_>>(), [dropped]);

    let mut writer = doc.unchecked();
    let same = serde_json::json!("## Two\n\n### Three");
    writer.store_field(None, "intro", same).unwrap();
    check(&doc, &[1, 2]);

    let mut fresh = row(STORAGE_V0_155_0);
    let items = fresh["main"]["payload"]["items"].as_array_mut().unwrap();
    items.remove(1);
    fresh["main"]["kind"] = "main".into();
    let fresh: Document = serde_json::from_value(fresh).unwrap();
    assert_eq!(check(&fresh, &[1, 2]), [vec![1], vec![1, 1]]);
}

/// A title an older row holds as a string prints the level it did under a kind
/// that reads its `title` field as blocks, through a save and a conform.
#[test]
fn an_older_rows_title_keeps_its_heading_level() {
    let quill = quill_from_yaml(
        r#"
quill: { name: q, version: "1.0.0", backend: typst, description: d }
schema:
  main: { fields: { title: { type: richtext, shape: blocks } } }
"#,
    );
    let row = serde_json::json!({
        "schema": crate::document::STORAGE_V0_154_0,
        "main": {
            "payload": {"items": [
                {"type": "quill", "value": "q@1.0"},
                {"type": "field", "key": "title", "value": "### Three"},
            ]},
            "body": {"text": "", "blocks": [{"id": "b0", "kind": "para"}]},
        },
    });
    let mut doc = Document::from_stored(&row.to_string()).unwrap().document;
    let level = |doc: &Document| {
        let plate = quill.compile_data(doc, test_date()).unwrap();
        heading_levels(&plate["title"])
    };
    assert_eq!(level(&doc), [3]);
    let saved = serde_json::to_string(&doc).unwrap();
    let loaded: Document = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded, doc);
    assert_eq!(level(&loaded), [3]);
    let mut written = loaded;
    let mut writer = written.unchecked();
    writer
        .store_field(None, "title", serde_json::json!("### Three"))
        .unwrap();
    assert_eq!(level(&written), [2]);
    let _ = quill.conform(&mut doc).unwrap();
    assert_eq!(level(&doc), [3]);
}

/// A string an older row's `$seed` holds seeds the levels the engine that
/// stored it printed, once `conform` has read it by its type: through saves on
/// either side, an edit of another kind's overlay and a revise. A `text` string
/// is its own characters, and a rewritten overlay counts from `##`.
#[test]
fn an_older_rows_seed_keeps_its_heading_levels() {
    use crate::document::{STORAGE_V0_154_0, SeedOverlay};
    let quill = quill_from_yaml(
        r#"
quill: { name: q, version: "1.0.0", backend: typst, description: d }
schema:
  main: { fields: {} }
  note:
    fields:
      intro: { type: richtext, shape: blocks }
      line: { type: richtext }
      code: { type: text, shape: lines }
      parts: { type: array, items: { type: richtext, shape: blocks } }
  other: { fields: { intro: { type: richtext, shape: blocks } } }
"#,
    );
    let row = serde_json::json!({
        "schema": STORAGE_V0_154_0,
        "main": {
            "payload": {"items": [
                {"type": "quill", "value": "q@1.0"},
                {"type": "seed", "value": {"note": {
                    "intro": "# One\n\n## Two\n\n<span>x</span>",
                    "line": "## Two",
                    "code": "## Two",
                    "parts": ["Two\n---", "plain *words*"],
                }}},
            ]},
            "body": {"text": "", "blocks": [{"id": "b0", "kind": "para"}]},
        },
    });
    let saved = |doc: &Document| -> Document {
        serde_json::from_str(&serde_json::to_string(doc).unwrap()).unwrap()
    };
    let overlay = |doc: &Document| doc.main().seed().unwrap()["note"].clone();
    let levels = |doc: &Document| {
        let overlay = SeedOverlay::from_json(&overlay(doc)).unwrap();
        let mut held = quill.empty_document();
        let card = quill.seed_card("note", Some(&overlay)).unwrap();
        held.unchecked().insert_card(None, card).unwrap();
        let plate = quill.compile_data(&held, test_date()).unwrap();
        let card = &plate["$cards"][0];
        assert_eq!(card["code"]["text"], "## Two");
        assert_eq!(card["line"]["text"], "## Two");
        [&card["intro"], &card["parts"][0]].map(heading_levels)
    };

    let mut doc = saved(&Document::from_stored(&row.to_string()).unwrap().document);
    let other = serde_json::json!({"intro": "## One"});
    let mut main = doc.main_mut();
    main.store_seed_overlay("other", other.clone()).unwrap();
    let _ = doc.revise(&doc.to_markdown()).unwrap();
    let doc = saved(&doc);

    let mut conformed = doc.clone();
    let told = quill.conform(&mut conformed).unwrap();
    let told = told.iter().map(|d| (d.code.as_deref(), d.path.as_deref()));
    let dropped = (
        Some(crate::document::DROPPED_CONSTRUCT),
        Some("$seed.note.intro"),
    );
    assert_eq!(told.collect::<Vec<_>>(), [dropped]);
    assert_eq!(levels(&conformed), [vec![1, 2], vec![2]]);
    assert_eq!(overlay(&conformed)["parts"][1], "plain *words*");
    assert_eq!(conformed.main().seed().unwrap()["other"], other);
    let settled = saved(&conformed);
    assert_eq!(settled, conformed);
    assert_eq!(quill.conform(&mut conformed).unwrap(), []);
    assert_eq!(conformed, settled);
    let again = quill.parse(&conformed.to_markdown()).unwrap().document;
    assert_eq!(levels(&again), [vec![1, 2], vec![2]]);

    let mut rewritten = doc.clone();
    let mut value = overlay(&doc);
    value["intro"] = "## One".into();
    let mut main = rewritten.main_mut();
    main.store_seed_overlay("note", value).unwrap();
    let _ = quill.conform(&mut rewritten).unwrap();
    assert_eq!(levels(&rewritten), [vec![1], vec![2]]);
}

/// A `richtext` field reads a plain `#` as `##` and warns, its text being no
/// place a card line could stand.
#[test]
fn a_plain_heading_in_a_field_reads_a_level_down_and_warns() {
    let quill = quill_from_yaml(
        r#"
quill: { name: q, version: "1.0.0", backend: typst, description: d }
schema:
  main:
    fields: { intro: { type: richtext, shape: blocks } }
"#,
    );
    let source = "~~~yaml\n$quill: q@1.0\nintro: |\n  # note :: One\n\n  ## Two\n~~~\n";
    let parsed = quill.parse(source).unwrap();
    let told = parsed.warnings.iter();
    let told = told.map(|d| (d.code.as_deref(), d.path.as_deref()));
    let stray = (Some(crate::document::STRAY_HEADING), Some("main.intro"));
    assert_eq!(told.collect::<Vec<_>>(), [stray]);
    let intro = parsed.document.main().payload().get("intro").unwrap();
    assert_eq!(heading_levels(intro.as_json()), [1, 1]);
}

/// A card whose fields are none the kind declares may be a YAML sample its line
/// took, and the warning says how to show one.
#[test]
fn an_undeclared_block_hints_at_showing_a_sample() {
    let quill = quill_from_yaml(TITLES);
    let hints = |card: &str| -> Vec<bool> {
        let source = format!("~~~yaml\n$quill: q@1.0\nstray: 1\n~~~\n\n# note ::\n\n{card}\n");
        let told = quill.validate(&Document::parse(&source).unwrap().document);
        let unknown = |d: &Diagnostic| d.code.as_deref() == Some("validation::unknown_field");
        let hints = told.into_iter().filter(unknown).map(|d| d.hint.unwrap());
        hints.map(|hint| hint.contains("as a sample")).collect()
    };
    assert_eq!(hints("```yaml\nhost: a\nport: 1\n```"), [false, true, true]);
    assert_eq!(hints("~~~yaml\n~~~\n\n```yaml\nhost: a\n```"), [false]);
    assert_eq!(hints("A sample:\n\n```yaml\nhost: a\n```"), [false]);
}

/// A value conform makes a title is one as soon as it lands, so a saved row
/// loads to the document that wrote it.
#[test]
fn a_conformed_title_is_the_titles_resting_form() {
    let quill = quill_from_yaml(TITLES);
    let source = "~~~yaml\n$quill: q@1.0\n~~~\n\n# chapter :: 2024\n";
    let doc = quill.parse(source).unwrap().document;
    assert_eq!(doc.cards()[0].title_markdown().as_deref(), Some("2024"));
    let saved = serde_json::to_string(&doc).unwrap();
    let loaded = Document::from_stored(&saved).unwrap();
    assert_eq!(loaded.warnings, []);
    assert_eq!(loaded.document, doc);
    assert_eq!(loaded.document.hash(), doc.hash());
    assert_eq!(serde_json::to_string(&loaded.document).unwrap(), saved);
}

/// A quill reads a title by its kind, so one it has read stands on its `#` line
/// and reads back from there to an equal document.
#[test]
fn a_read_title_stands_on_its_line_and_reads_back() {
    let quill = quill_from_yaml(
        r#"
quill: { name: q, version: "1.0.0", backend: typst, description: d }
schema:
  main: { title: { description: t }, fields: {} }
  literal: { fields: { title: { type: text } } }
  dated: { fields: { title: { type: date } } }
"#,
    );
    let source = "~~~yaml\n$quill: q@1.0\ntitle: a *b*\n~~~\n\n\
                  # literal ::\n\n~~~yaml\ntitle: 2 * 3 * 4\n~~~\n\n\
                  # dated ::\n\n~~~yaml\ntitle: 2026-01-12\n~~~\n";
    let doc = quill.parse(source).unwrap().document;
    let written = doc.to_markdown();
    for line in [
        "# a *b*\n",
        "# literal :: 2 \\* 3 \\* 4\n",
        "# dated :: 2026-01-12\n",
    ] {
        assert!(written.contains(line), "{written}");
    }
    let read = quill.parse(&written).unwrap();
    assert_eq!(read.warnings, []);
    assert_eq!(read.document, doc);
}

/// A string read as markdown says what that reading drops, once the kind is
/// known to read it so; clearing a title says which anchors went with it.
#[test]
fn a_title_reports_what_it_loses() {
    let quill = quill_from_yaml(TITLES);
    let dropped = |parsed: &crate::document::Parsed| -> Vec<Option<String>> {
        let warnings = parsed.warnings.iter();
        warnings
            .filter(|w| w.code.as_deref() == Some(crate::document::DROPPED_CONSTRUCT))
            .map(|w| w.path.clone())
            .collect()
    };
    let title = "The <blink>Long</blink> Night";
    let source = format!("~~~yaml\n$quill: q@1.0\ntitle: {title}\n~~~\n");
    let parsed = quill.parse(&source).unwrap();
    assert_eq!(dropped(&parsed), [Some("main.title".to_string())]);
    let authored = serde_json::json!({ "title": title });
    let parsed = quill.from_authoring(&authored).unwrap();
    assert_eq!(dropped(&parsed), [Some("main.title".to_string())]);

    let mut row = serde_json::to_value(&parsed.document).unwrap();
    row["main"]["title"]["anchors"] = serde_json::json!([{"id": "c1", "start": 4, "end": 8}]);
    let mut doc: Document = serde_json::from_value(row).unwrap();
    let set = quill.writer(&mut doc).set("title", "").unwrap();
    assert_eq!(doc.main().title(), None);
    assert_eq!(set.dropped_anchors.len(), 1);
}

/// A title waiting as a string reads as the line conform makes of it, so the
/// text a form reads revises it to itself. One that reads as a space is none.
#[test]
fn a_title_waiting_as_a_string_reads_as_its_line() {
    let quill = quill_from_yaml(TITLES);
    for (title, read) in [
        ("[a]: b", "\\[a\\]: b"),
        ("- x", "\\- x"),
        ("1. x", "1\\. x"),
    ] {
        let source = format!("~~~yaml\n$quill: q@1.0\ntitle: \"{title}\"\n~~~\n");
        let mut doc = Document::parse(&source).unwrap().document;
        let text = quill.reader(&doc).get("title").unwrap().unwrap();
        assert_eq!(text.as_str(), Some(read));
        let content = quill.reader(&doc).get_content("title").unwrap().unwrap();
        assert_eq!(content.text, title);
        let mut writer = quill.writer(&mut doc);
        let receipt = writer.revise("title", read, None).unwrap();
        assert!(receipt.applied.is_empty(), "{:?}", receipt.applied);
    }
    let blank = "~~~yaml\n$quill: q@1.0\ntitle: \"&#32;\"\n~~~\n";
    assert_eq!(quill.parse(blank).unwrap().document.main().title(), None);
}
