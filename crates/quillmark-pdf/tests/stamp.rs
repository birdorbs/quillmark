//! Acceptance tests for the stamp spine: build a tiny traditional-xref base PDF
//! with pdf-writer, stamp it, reparse with lopdf. A value lands in `/V` for a
//! viewer that synthesizes appearances, and in the widget's own `/AP` for one
//! that does not.

use std::collections::HashMap;

use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};
use pdf_writer::types::AnnotationType;

use quillmark_fixtures::pdf::{BasePdf, Held, RAW_OBJECT};
use quillmark_pdf::{
    AppearanceStates, CHECKBOX_ON_STATE, FieldSpec, FieldType, StampOptions, regions_of, stamp,
};

/// An `n`-page US-Letter base satisfying the spine's input contract.
fn build_base_pdf(n: usize) -> Vec<u8> {
    BasePdf::letter(n).build()
}

/// A schema-bound single-line text field carrying `value`.
fn text_field(name: &str, schema: &str, page: usize, rect: [f32; 4], value: &str) -> FieldSpec {
    let mut spec = FieldSpec::new(
        name.into(),
        page,
        rect,
        FieldType::Text { multiline: false },
    );
    spec.schema_field = Some(schema.into());
    spec.value = Some(value.into());
    spec
}

fn all_four_fields() -> Vec<FieldSpec> {
    let mut full = text_field(
        "FullName",
        "full_name",
        0,
        [180.0, 700.0, 520.0, 720.0],
        "Dwight Space",
    );
    full.tooltip = Some("Full legal name".into());

    let mut comments = FieldSpec::new(
        "Comments".into(),
        0,
        [180.0, 600.0, 520.0, 680.0],
        FieldType::Text { multiline: true },
    );
    comments.schema_field = Some("comments".into());

    let mut agree = FieldSpec::new(
        "Agree".into(),
        0,
        [180.0, 560.0, 194.0, 574.0],
        FieldType::Checkbox,
    );
    agree.schema_field = Some("agree".into());
    agree.value = Some(CHECKBOX_ON_STATE.into());

    let mut color = FieldSpec::new(
        "FavoriteColor".into(),
        0,
        [180.0, 520.0, 520.0, 540.0],
        FieldType::Choice {
            options: vec!["red".into(), "green".into(), "blue".into()],
        },
    );
    color.schema_field = Some("favorite_color".into());
    color.value = Some("green".into());

    vec![full, comments, agree, color]
}

/// A stamped document, its AcroForm dict, and its `/T` → widget map.
type Stamped = (Document, Dictionary, HashMap<String, Dictionary>);

fn stamped_with(base: Vec<u8>, fields: &[FieldSpec], opts: &StampOptions) -> Stamped {
    quillmark_fixtures::acroform::parse(&stamp(base, fields, opts).expect("stamp ok").pdf)
}

fn stamped_on(base: Vec<u8>, fields: &[FieldSpec]) -> Stamped {
    stamped_with(base, fields, &StampOptions::default())
}

/// [`stamped_on`] a one-page base.
fn stamped(fields: &[FieldSpec]) -> Stamped {
    stamped_on(build_base_pdf(1), fields)
}

fn stamp_plain(base: Vec<u8>, fields: &[FieldSpec]) -> Document {
    let out = stamp(base, fields, &StampOptions::default()).expect("stamp ok");
    Document::load_mem(&out.pdf).expect("lopdf reparse")
}

/// The value at `path`, `/`-separated keys below `dict`, following a reference
/// on the way to it but not one it is.
fn at<'a>(doc: &'a Document, dict: &'a Dictionary, path: &str) -> &'a Object {
    let (parents, key) = path.rsplit_once('/').unwrap_or(("", path));
    let dict = parents
        .split('/')
        .filter(|key| !key.is_empty())
        .fold(dict, |dict, key| {
            dict.get_deref(key.as_bytes(), doc)
                .and_then(Object::as_dict)
                .unwrap_or_else(|e| panic!("/{key} of {path}: {e}"))
        });
    dict.get(key.as_bytes())
        .unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn name_at<'a>(doc: &'a Document, dict: &'a Dictionary, path: &str) -> &'a [u8] {
    at(doc, dict, path).as_name().unwrap()
}

fn id_at(doc: &Document, dict: &Dictionary, path: &str) -> ObjectId {
    at(doc, dict, path).as_reference().unwrap()
}

#[test]
fn a_text_cap_stamps_as_max_len() {
    let mut capped = text_field("Ssn", "ssn", 0, [72.0, 700.0, 300.0, 720.0], "123456789");
    capped.max_len = Some(9);
    let uncapped = text_field("Name", "name", 0, [72.0, 660.0, 300.0, 680.0], "Pam");
    let (_, _, by_name) = stamped(&[capped, uncapped]);
    assert_eq!(by_name["Ssn"].get(b"MaxLen").unwrap().as_i64().unwrap(), 9);
    assert!(by_name["Name"].get(b"MaxLen").is_err());
}

#[test]
fn stamps_all_four_field_types_into_valid_acroform() {
    let (doc, af, by_name) = stamped(&all_four_fields());

    assert!(af.get(b"NeedAppearances").unwrap().as_bool().unwrap());
    assert!(af.get(b"SigFlags").is_err(), "no signature → no SigFlags");

    at(&doc, &af, "DR/Font/Helv");
    assert_eq!(by_name.len(), 4);

    let full = &by_name["FullName"];
    assert_eq!(full.get(b"FT").unwrap().as_name().unwrap(), b"Tx");
    assert_eq!(full.get(b"V").unwrap().as_str().unwrap(), b"Dwight Space");
    assert!(full.get(b"DA").is_ok(), "text field carries /DA");
    assert_eq!(
        full.get(b"TU").unwrap().as_str().unwrap(),
        b"Full legal name"
    );
    assert_eq!(full.get(b"Subtype").unwrap().as_name().unwrap(), b"Widget");

    let comments = &by_name["Comments"];
    let ff = comments.get(b"Ff").unwrap().as_i64().unwrap();
    assert_eq!(ff & (1 << 12), 1 << 12, "multiline flag set");
    assert!(comments.get(b"V").is_err(), "blank field has no /V");

    let agree = &by_name["Agree"];
    assert_eq!(agree.get(b"FT").unwrap().as_name().unwrap(), b"Btn");
    assert_eq!(agree.get(b"V").unwrap().as_name().unwrap(), b"Yes");
    assert_eq!(agree.get(b"AS").unwrap().as_name().unwrap(), b"Yes");

    let color = &by_name["FavoriteColor"];
    assert_eq!(color.get(b"FT").unwrap().as_name().unwrap(), b"Ch");
    let cff = color.get(b"Ff").unwrap().as_i64().unwrap();
    assert_eq!(cff & (1 << 17), 1 << 17, "combo flag set");
    let opts = color.get(b"Opt").unwrap().as_array().unwrap();
    assert_eq!(opts.len(), 3);
    assert_eq!(color.get(b"V").unwrap().as_str().unwrap(), b"green");

    let regions = regions_of(&all_four_fields());
    assert_eq!(regions.len(), 4);
    let agree_region = regions.iter().find(|r| r.field == "agree").unwrap();
    assert_eq!(agree_region.rect, [180.0, 560.0, 194.0, 574.0]);
}

#[test]
fn signature_field_sets_sigflags() {
    let mut sig = FieldSpec::new(
        "Signature".into(),
        1,
        [180.0, 100.0, 520.0, 140.0],
        FieldType::Signature,
    );
    sig.schema_field = Some("signature".into());
    let (doc, af, w) = stamped_on(build_base_pdf(2), &[sig]);
    assert_eq!(af.get(b"SigFlags").unwrap().as_i64().unwrap(), 1);
    assert_eq!(
        w["Signature"].get(b"FT").unwrap().as_name().unwrap(),
        b"Sig"
    );
    assert!(w["Signature"].get(b"AP").is_err(), "nothing signed to draw");
    let page2 = doc.get_dictionary(doc.get_pages()[&2]).unwrap();
    assert!(
        page2.has(b"Annots"),
        "signature widget added to page 2 /Annots"
    );
}

/// `pdf` with `replacement` in place of the first `needle`: of its own length
/// unless past the xref table, whose offsets are not rewritten.
fn edited(pdf: &[u8], needle: &[u8], replacement: &[u8]) -> Vec<u8> {
    let at = find_sub(pdf, needle);
    assert!(needle.len() == replacement.len() || at > find_sub(pdf, b"\nxref\n"));
    [&pdf[..at], replacement, &pdf[at + needle.len()..]].concat()
}

/// `pdf` with `entry` written into its trailer.
fn with_trailer(pdf: &[u8], entry: &str) -> Vec<u8> {
    edited(
        pdf,
        b"trailer\n<<",
        format!("trailer\n<< {entry}").as_bytes(),
    )
}

fn find_sub(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .position(|w| w == needle)
        .unwrap_or_else(|| panic!("needle {:?} not found", String::from_utf8_lossy(needle)))
}

/// A base whose trailer `/Info` is a reference to an object holding `info`.
fn base_with_info(info: &str) -> Vec<u8> {
    let base = BasePdf::letter(1).raw_object(info).build();
    with_trailer(&base, &format!("/Info {RAW_OBJECT} 0 R"))
}

/// A field-less stamp writes `/Producer` alone: no `/AcroForm`, and a hex
/// `/Title` glued to the closing `>>` survives the `/Info` rewrite.
#[test]
fn no_fields_stamps_info_producer_alone() {
    let base = base_with_info("<< /Producer (Base) /Title <FEFF00E9>>>");
    let doc = stamp_plain(base, &[]);
    assert!(doc.catalog().unwrap().get(b"AcroForm").is_err());
    let text = |key: &str| at(&doc, &doc.trailer, key).as_str().unwrap();
    assert_eq!(
        text("Info/Producer"),
        format!("Quillmark {}", env!("CARGO_PKG_VERSION")).as_bytes()
    );
    assert_eq!(text("Info/Title"), [0xFE, 0xFF, 0x00, 0xE9]);
}

/// An `/Info` reference ending at no dictionary is read as no `/Info`: the
/// stamp writes a fresh one rather than failing.
#[test]
fn an_info_reference_to_a_non_dict_gets_a_fresh_info() {
    let doc = stamp_plain(base_with_info("42"), &[]);
    assert_ne!(id_at(&doc, &doc.trailer, "Info").0, RAW_OBJECT as u32);
    at(&doc, &doc.trailer, "Info/Producer");
}

/// An attached PDF that does not compress is a stream holding that file as it
/// is, whose own `endstream` and object headers are not the base's.
#[test]
fn an_attached_pdfs_objects_are_not_the_bases() {
    let attached = "<< /Length 1 >>\nstream\nx\nendstream\nendobj\n\
                    3 0 obj\n<< /Type /Font >>\nendobj\n";
    let base = BasePdf::letter(1)
        .raw_object(format!(
            "<< /Length {} >>\nstream\n{attached}\nendstream",
            attached.len()
        ))
        .build();
    let field = text_field("Name", "name", 0, [10.0, 10.0, 90.0, 30.0], "Pam");
    let doc = stamp_plain(base, &[field]);
    let page = doc.get_dictionary((3, 0)).unwrap();
    assert_eq!(name_at(&doc, page, "Type"), b"Page");
    assert!(page.get(b"Contents").is_ok());
}

/// Every base or field the spine's input contract refuses, refused under its
/// code rather than stamped or panicking.
#[test]
fn an_out_of_contract_input_is_refused_under_its_code() {
    let field = || text_field("X", "x", 0, [10.0, 10.0, 100.0, 30.0], "hi");
    let replaced = |pairs: &[(&[u8], &[u8])]| {
        let mut base = build_base_pdf(1);
        for (needle, replacement) in pairs {
            base = edited(&base, needle, replacement);
        }
        base
    };
    let mut off_page = FieldSpec::new("X".into(), 5, [0.0, 0.0, 10.0, 10.0], FieldType::Signature);
    off_page.schema_field = Some("x".into());

    let mut cases: Vec<(&str, Vec<u8>, Vec<FieldSpec>, &str)> = vec![
        (
            "rotated page",
            BasePdf::letter(1).page_raw("Rotate", " 90").build(),
            vec![field()],
            "pdf::rotated_page",
        ),
        (
            "indirect /Rotate",
            BasePdf::letter(1)
                .raw_object("90")
                .page_raw("Rotate", format!(" {RAW_OBJECT} 0 R"))
                .build(),
            vec![field()],
            "pdf::parse",
        ),
        (
            "encrypted",
            with_trailer(&build_base_pdf(1), "/Encrypt 1 0 R"),
            vec![],
            "pdf::encrypted",
        ),
        (
            "xref stream",
            replaced(&[(b"xref\n0 5", b"1 0 obj\n")]),
            vec![],
            "pdf::xref_stream",
        ),
        (
            "a startxref naming no section",
            replaced(&[(b"xref\n0 ", b"\n\n\n\n\n0 ")]),
            vec![],
            "pdf::parse",
        ),
        // Two `/AcroForm` keys are undefined per spec.
        (
            "existing /AcroForm",
            BasePdf::letter(1)
                .catalog_raw("AcroForm", " << /Fields [] >>")
                .build(),
            vec![field()],
            "pdf::existing_acroform",
        ),
        (
            "non-zero generation catalog",
            replaced(&[(b"1 0 obj", b"1 2 obj"), (b"/Root 1 0 R", b"/Root 1 2 R")]),
            vec![],
            "pdf::nonzero_generation",
        ),
        (
            "non-zero generation page",
            replaced(&[(b"3 0 obj", b"3 4 obj")]),
            vec![field()],
            "pdf::nonzero_generation",
        ),
        // A reference naming no object reads as absent, so this one names the
        // page's content stream.
        (
            "indirect /Annots",
            BasePdf::letter(1).page_raw("Annots", " 4 0 R").build(),
            vec![field()],
            "pdf::indirect_annots",
        ),
        (
            "a /Kids that is a reference, not an array",
            replaced(&[(b"/Kids [3 0 R]", b"/Kids 3 0 R  ")]),
            vec![field()],
            "pdf::parse",
        ),
        (
            "a /Kids that is a number",
            replaced(&[(b"/Kids [3 0 R]", b"/Kids 5      ")]),
            vec![field()],
            "pdf::parse",
        ),
        (
            "a hybrid file",
            with_trailer(&build_base_pdf(1), "/XRefStm 9"),
            vec![],
            "pdf::xref_stream",
        ),
        (
            "an xref stream behind /Prev",
            {
                let base = build_base_pdf(1);
                with_trailer(&base, &format!("/Prev {}", find_sub(&base, b"1 0 obj")))
            },
            vec![],
            "pdf::xref_stream",
        ),
        (
            "near-u32::MAX /Size",
            replaced(&[(b"/Size 5", b"/Size 4294967295")]),
            vec![],
            "pdf::write",
        ),
        (
            "a reference near u32::MAX",
            BasePdf::letter(1).page_raw("X", " 4294967294 0 R").build(),
            vec![],
            "pdf::write",
        ),
        // Ids seeded from here fit a `u32` but not the `i32` a reference holds.
        (
            "/Size past i32::MAX",
            replaced(&[(b"/Size 5", b"/Size 2147483648")]),
            vec![field()],
            "pdf::write",
        ),
        (
            "field past the last page",
            build_base_pdf(1),
            vec![off_page],
            "pdf::update_parse",
        ),
    ];
    // pdf-writer prints a non-finite float verbatim, which parses as no PDF number.
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        cases.push((
            "non-finite rect",
            build_base_pdf(1),
            vec![text_field("X", "x", 0, [10.0, bad, 100.0, 30.0], "hi")],
            "pdf::bad_rect",
        ));
    }
    for (what, base, fields, code) in cases {
        let err = stamp(base, &fields, &StampOptions::default())
            .expect_err(&format!("{what} is refused"));
        assert_eq!(err.code, code, "{what}: {}", err.message);
    }
}

#[test]
fn inline_annots_are_merged_not_replaced() {
    let base = BasePdf::letter(1).annot(0, AnnotationType::Text, Held::Referenced);
    let existing = Object::Reference((5, 0));
    let field = text_field("X", "x", 0, [10.0, 10.0, 100.0, 30.0], "hi");
    let doc = stamp_plain(base.build(), &[field]);
    let page = doc.get_dictionary((3, 0)).unwrap();
    let annots = at(&doc, page, "Annots").as_array().unwrap();
    assert_eq!(annots.len(), 2);
    assert_eq!(annots[0], existing);
}

/// A reader that finds an object elsewhere repairs a wrong table, so this reads
/// the table itself. Overwriting low ids beside fresh high ones leaves gaps.
#[test]
fn each_xref_entry_points_at_the_object_it_numbers() {
    let out = stamp(
        build_base_pdf(1),
        &all_four_fields(),
        &StampOptions::default(),
    )
    .expect("stamp ok")
    .pdf;
    // One char a byte, so an offset indexes it.
    let text: String = out
        .iter()
        .map(|&b| if b.is_ascii() { b as char } else { '?' })
        .collect();
    let (_, table) = text.rsplit_once("\nxref\n").expect("appended xref");
    let (table, _) = table.split_once("trailer").expect("trailer");

    let mut lines = table.lines();
    let mut subsections = 0;
    while let Some(header) = lines.next() {
        subsections += 1;
        let (first, count) = header.split_once(' ').expect("subsection header");
        let first: usize = first.parse().expect("first id");
        for id in first..first + count.parse::<usize>().expect("count") {
            let offset: usize = lines.next().expect("entry")[..10].parse().expect("offset");
            assert!(
                text[offset..].starts_with(&format!("{id} 0 obj")),
                "object {id}"
            );
        }
    }
    assert!(subsections >= 2, "{table}");
}

/// `font_size` is public, so the spine cannot assume the Typst helper's asserts
/// ran, and a `/DA` reading `NaN Tf` parses as no PDF number.
#[test]
fn a_nonsense_font_size_falls_back_to_auto_rather_than_forging_a_da() {
    for bad in [f32::NAN, f32::INFINITY, -12.0] {
        let mut date = text_field("Date", "date", 0, [180.0, 700.0, 520.0, 720.0], "today");
        date.font_size = Some(bad);
        let out = stamp(build_base_pdf(1), &[date], &StampOptions::default()).expect("stamp ok");
        let text = String::from_utf8_lossy(&out.pdf);
        assert!(text.contains("/Helv 0 Tf 0 g"), "{bad}");
        for token in ["NaN", "inf", "-12 Tf"] {
            assert!(!text.contains(token), "{bad} leaked {token:?} into the PDF");
        }
    }
}

/// A viewer synthesizing a checkbox's caption under `/NeedAppearances` needs
/// the check font in `/DR`: in Helvetica the check glyph is the digit `4`. A
/// checkbox's own `font` names nothing, so it registers nothing.
#[test]
fn a_form_registers_the_faces_its_widgets_draw_with_and_no_other() {
    use quillmark_pdf::{CHECK_FONT, CHECK_FONT_RESOURCE, FormFont};
    let faces = |mut field: FieldSpec| {
        field.font = FormFont::Times;
        let (doc, af, w) = stamped(&[field]);
        let fonts = at(&doc, &af, "DR/Font").as_dict().unwrap();
        let faces: Vec<Vec<u8>> = fonts
            .iter()
            .map(|(_, font)| {
                let font = doc.get_dictionary(font.as_reference().unwrap()).unwrap();
                name_at(&doc, font, "BaseFont").to_vec()
            })
            .collect();
        let widget = w.into_values().next().unwrap();
        (
            faces,
            String::from_utf8_lossy(widget.get(b"DA").unwrap().as_str().unwrap()).into_owned(),
        )
    };
    let times = &b"Times-Roman"[..];

    let (registered, da) = faces(checkbox(None));
    assert!(registered.iter().any(|face| face == CHECK_FONT));
    assert!(!registered.iter().any(|face| face == times));
    assert!(da.starts_with(&format!("/{CHECK_FONT_RESOURCE} ")), "{da}");

    let (registered, da) = faces(text_field("X", "x", 0, [10.0, 10.0, 100.0, 30.0], "hi"));
    assert!(registered.iter().any(|face| face == times));
    assert!(!registered.iter().any(|face| face == CHECK_FONT));
    assert!(da.starts_with("/TiRo "), "{da}");
}

/// A widget's `/AP` `/N` stream object, or `None` when it bakes no appearance.
fn normal_appearance<'a>(doc: &'a Document, w: &Dictionary) -> Option<&'a lopdf::Stream> {
    let ap = w.get(b"AP").ok()?.as_dict().expect("/AP is a dict");
    let n = ap.get(b"N").expect("/AP carries /N");
    doc.get_object(n.as_reference().expect("/N is one indirect stream"))
        .unwrap()
        .as_stream()
        .ok()
}

/// A widget's `/AP` `/N` state dictionary, each state name resolved to its
/// stream, in name order.
fn appearance_states<'a>(doc: &'a Document, w: &Dictionary) -> Vec<(Vec<u8>, &'a lopdf::Stream)> {
    let ap = w.get(b"AP").expect("/AP").as_dict().expect("/AP is a dict");
    let n = ap
        .get(b"N")
        .expect("/AP carries /N")
        .as_dict()
        .expect("/N is a state dictionary");
    let mut states: Vec<_> = n
        .iter()
        .map(|(name, stream)| {
            let id = stream
                .as_reference()
                .expect("a state is one indirect stream");
            (
                name.clone(),
                doc.get_object(id).unwrap().as_stream().expect("a stream"),
            )
        })
        .collect();
    states.sort_by(|a, b| a.0.cmp(&b.0));
    states
}

fn bbox(stream: &lopdf::Stream) -> Vec<f32> {
    stream
        .dict
        .get(b"BBox")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_float().unwrap())
        .collect()
}

fn checkbox(value: Option<&str>) -> FieldSpec {
    let mut agree = FieldSpec::new(
        "Agree".into(),
        0,
        [180.0, 560.0, 194.0, 574.0],
        FieldType::Checkbox,
    );
    agree.schema_field = Some("agree".into());
    agree.value = value.map(str::to_string);
    agree
}

/// ISO 32000-1 §12.7.4.2.3: a check box's appearance dictionary names its on
/// state and `Off`, and `/AS` selects one. Both ride every box whatever its
/// value, so a filler toggling it has the other state to show.
#[test]
fn a_checkbox_carries_both_states_and_as_names_its_value() {
    for (value, state) in [
        (Some(CHECKBOX_ON_STATE), CHECKBOX_ON_STATE),
        (None, "Off"),
        (Some("Off"), "Off"),
    ] {
        let (doc, _, w) = stamped(&[checkbox(value)]);
        let agree = &w["Agree"];
        for key in [&b"AS"[..], b"V"] {
            assert_eq!(
                agree.get(key).unwrap().as_name().unwrap(),
                state.as_bytes(),
                "{value:?}"
            );
        }

        let states = appearance_states(&doc, agree);
        let names: Vec<&[u8]> = states.iter().map(|(name, _)| name.as_slice()).collect();
        assert_eq!(
            names,
            [&b"Off"[..], CHECKBOX_ON_STATE.as_bytes()],
            "{value:?}"
        );
        let (off, on) = (states[0].1, states[1].1);

        assert_eq!(
            bbox(on),
            [0.0, 0.0, 14.0, 14.0],
            "the box moved to the origin"
        );
        assert_eq!(bbox(off), bbox(on), "both states cover the one box");
        let drawn = String::from_utf8_lossy(&on.content).into_owned();
        assert!(
            drawn.contains("/ZaDb") && drawn.contains("(4) Tj"),
            "on draws the mark: {drawn}"
        );
        assert!(
            off.content.is_empty(),
            "off is on without its mark, which is all on draws"
        );
    }
}

/// The document a rasterizer reading `/N` only as a stream draws: each box's
/// `/N` is the state its `/AS` names.
#[test]
fn a_selected_states_stamp_writes_the_one_stream_as_names() {
    let opts = StampOptions {
        states: AppearanceStates::Selected,
        ..StampOptions::default()
    };
    for (value, marked) in [(Some(CHECKBOX_ON_STATE), true), (None, false)] {
        let (doc, _, w) = stamped_with(build_base_pdf(1), &[checkbox(value)], &opts);
        let n = normal_appearance(&doc, &w["Agree"]).expect("a box draws its state");
        assert_eq!(
            String::from_utf8_lossy(&n.content).contains("(4) Tj"),
            marked,
            "{value:?}"
        );
    }
}

#[test]
fn a_value_is_baked_into_the_widgets_own_appearance_stream() {
    let (doc, af, w) = stamped(&all_four_fields());

    let full = normal_appearance(&doc, &w["FullName"]).expect("a filled text field bakes an /AP");
    assert_eq!(
        full.dict.get(b"Subtype").unwrap().as_name().unwrap(),
        b"Form",
        "the appearance is a Form XObject"
    );
    // `/BBox` is the field box moved to the origin, so a consumer maps it onto
    // `/Rect` without a translation and clips the value to the box.
    assert_eq!(bbox(full), [0.0, 0.0, 340.0, 20.0]);
    let drawn = String::from_utf8_lossy(&full.content).into_owned();
    assert!(drawn.contains("(Dwight Space) Tj"), "{drawn}");

    // The face the stream selects resolves in the appearance's own
    // `/Resources`, not the page's, and is the same object `/DR` registers.
    assert_eq!(
        id_at(&doc, &full.dict, "Resources/Font/Helv"),
        id_at(&doc, &af, "DR/Font/Helv")
    );

    let color = normal_appearance(&doc, &w["FavoriteColor"]).expect("a chosen option bakes an /AP");
    assert!(String::from_utf8_lossy(&color.content).contains("(green) Tj"));

    assert!(
        w["Comments"].get(b"AP").is_err(),
        "a blank field bakes nothing to draw"
    );
}

#[test]
fn a_face_an_appearance_draws_with_declares_the_encoding_it_writes() {
    let (doc, _, w) = stamped(&all_four_fields());
    let text = normal_appearance(&doc, &w["FullName"]).unwrap();
    assert_eq!(
        name_at(&doc, &text.dict, "Resources/Font/Helv/Encoding"),
        b"WinAnsiEncoding",
        "the stream writes WinAnsi bytes, so the face must read them as such"
    );
    let on = appearance_states(&doc, &w["Agree"])[1].1;
    let mark = doc
        .get_dictionary(id_at(&doc, &on.dict, "Resources/Font/ZaDb"))
        .unwrap();
    assert!(
        mark.get(b"Encoding").is_err(),
        "the symbol face keeps its built-in encoding, where the check glyph lives"
    );
}

#[test]
fn a_non_winansi_value_draws_substituted_while_the_field_keeps_it_whole() {
    let value = "\u{65e5}\u{672c} Caf\u{e9}";
    let (doc, _, w) = stamped(&[text_field(
        "FullName",
        "full_name",
        0,
        [180.0, 700.0, 520.0, 720.0],
        value,
    )]);

    let drawn = normal_appearance(&doc, &w["FullName"]).expect("an appearance");
    let want: &[u8] = &[b'?', b'?', b' ', b'C', b'a', b'f', 0xE9];
    assert!(
        drawn.content.windows(want.len()).any(|c| c == want),
        "{}",
        String::from_utf8_lossy(&drawn.content)
    );

    let mut utf16be = vec![0xFE, 0xFF];
    for unit in value.encode_utf16() {
        utf16be.extend_from_slice(&unit.to_be_bytes());
    }
    assert_eq!(
        w["FullName"].get(b"V").unwrap().as_str().unwrap(),
        utf16be.as_slice(),
        "/V is the source of truth and keeps every code point"
    );
}

/// With fields or without, over a base that states no preferences, states some
/// inline, or names them by reference.
#[test]
fn actual_size_asks_for_no_print_scaling_and_keeps_the_other_preferences() {
    let held = "<< /DisplayDocTitle true /PrintScaling /AppDefault >>";
    let by_ref = format!(" {RAW_OBJECT} 0 R");
    let bases = [
        (BasePdf::letter(1), false),
        (
            BasePdf::letter(1).catalog_raw("ViewerPreferences", held),
            true,
        ),
        (
            BasePdf::letter(1)
                .raw_object(held)
                .catalog_raw("ViewerPreferences", by_ref),
            true,
        ),
    ];
    let opts = StampOptions {
        actual_size: true,
        ..StampOptions::default()
    };
    for (base, titled) in bases {
        for fields in [vec![], all_four_fields()] {
            let out = stamp(base.build(), &fields, &opts).expect("stamp ok").pdf;
            let doc = Document::load_mem(&out).expect("lopdf reparse");
            let catalog = doc.catalog().unwrap();
            let prefs = catalog
                .get(b"ViewerPreferences")
                .unwrap()
                .as_dict()
                .unwrap();
            let scaling = prefs.get(b"PrintScaling").unwrap();
            assert_eq!(scaling.as_name().unwrap(), b"None");
            assert_eq!(prefs.get(b"DisplayDocTitle").is_ok(), titled);
            assert_eq!(catalog.get(b"AcroForm").is_ok(), !fields.is_empty());
        }
    }
}

/// A base reference at or above `/Size` names no object, and still names none
/// once the update writes its objects.
#[test]
fn a_reference_past_size_names_no_object_the_update_writes() {
    let base = BasePdf::letter(1)
        .page_raw("Annots", " [6 0 R]")
        .page_raw("X", " 9 %c\n0 R")
        .build();
    let doc = stamp_plain(base, &all_four_fields());
    for id in [6, 9] {
        assert!(doc.get_object((id, 0)).is_err(), "object {id} is written");
    }
}

fn radio(on: &str, value: Option<&str>, x: f32) -> FieldSpec {
    let mut button = FieldSpec::new(
        "Color".into(),
        0,
        [x, 560.0, x + 14.0, 574.0],
        FieldType::Radio { on: on.into() },
    );
    button.schema_field = Some("color".into());
    button.value = value.map(str::to_string);
    button
}

/// A lone button may be cleared, and buttons named for one value turn on
/// together: a filler can tell them apart only by their flags.
#[test]
fn a_radio_fields_flags_follow_its_buttons() {
    let flags = |buttons: &[FieldSpec]| {
        let (_, _, w) = stamped(buttons);
        w["Color"].get(b"Ff").unwrap().as_i64().unwrap()
    };
    let (radio_flag, no_toggle_off, unison) = (1 << 15, 1 << 14, 1 << 25);
    assert_eq!(flags(&[button("red", 10.0)]), radio_flag);
    assert_eq!(
        flags(&[button("red", 10.0), button("blue", 30.0)]),
        radio_flag | no_toggle_off
    );
    assert_eq!(
        flags(&[button("red", 10.0), button("red", 30.0)]),
        radio_flag | no_toggle_off | unison
    );

    let (_, _, w) = stamped(&[
        radio("red", Some("green"), 10.0),
        radio("blue", Some("green"), 30.0),
    ]);
    assert_eq!(
        w["Color"].get(b"V").unwrap().as_name().unwrap(),
        b"Off",
        "a value no button is named for checks none"
    );
}

fn button(on: &str, x: f32) -> FieldSpec {
    radio(on, None, x)
}

#[test]
fn widgets_of_one_field_that_disagree_are_refused() {
    let refused = |fields: &[FieldSpec]| {
        stamp(build_base_pdf(1), fields, &StampOptions::default())
            .expect_err("refused")
            .code
    };
    let other = text_field("Color", "color", 0, [10.0, 10.0, 100.0, 30.0], "red");
    assert_eq!(
        refused(&[button("red", 10.0), other]),
        "pdf::conflicting_field"
    );
    assert_eq!(
        refused(&[
            radio("red", Some("red"), 10.0),
            radio("blue", Some("blue"), 30.0)
        ]),
        "pdf::conflicting_field"
    );
    for on in ["", "Off"] {
        assert_eq!(refused(&[button(on, 10.0)]), "pdf::bad_on_state", "{on:?}");
    }
}

/// Each widget's `/StructParent` key and the `Form` element the parent tree
/// files under it, whose `OBJR` must name that widget.
fn form_elements_by_widget(doc: &Document) -> Vec<(ObjectId, Dictionary)> {
    let nums = at(
        doc,
        doc.catalog().unwrap(),
        "StructTreeRoot/ParentTree/Nums",
    )
    .as_array()
    .unwrap();
    let page = doc.get_dictionary((3, 0)).unwrap();
    let annots = at(doc, page, "Annots").as_array().unwrap();
    let element = |annot: &Object| {
        let widget_id = annot.as_reference().unwrap();
        let widget = doc.get_dictionary(widget_id).unwrap();
        let key = at(doc, widget, "StructParent");
        let pair = nums
            .chunks(2)
            .find(|pair| pair[0] == *key)
            .unwrap_or_else(|| panic!("/ParentTree has key {key:?}"));
        let form = doc.get_dictionary(pair[1].as_reference().unwrap());
        (widget_id, form.unwrap().clone())
    };
    annots.iter().map(element).collect()
}

#[test]
fn on_a_tagged_base_every_widget_kids_included_is_a_form_element_under_the_top_element() {
    let mut fields = all_four_fields();
    for (on, x) in [("yes", 180.0), ("no", 220.0)] {
        let mut pick = radio(on, Some("no"), x);
        pick.name = "Pick".into();
        fields.push(pick);
    }
    let stamped = stamp(
        BasePdf::letter(1).tagged().build(),
        &fields,
        &StampOptions::default(),
    )
    .expect("stamp ok");
    assert!(stamped.warnings.is_empty());
    let doc = Document::load_mem(&stamped.pdf).expect("lopdf reparse");

    let catalog = doc.catalog().unwrap();
    let top = id_at(&doc, catalog, "StructTreeRoot/K");
    let forms = form_elements_by_widget(&doc);
    assert_eq!(forms.len(), fields.len());
    for (widget_id, form) in &forms {
        assert_eq!(name_at(&doc, form, "S"), b"Form");
        assert_eq!(id_at(&doc, form, "P"), top);
        assert_eq!(id_at(&doc, form, "K/Obj"), *widget_id);
    }
    assert_eq!(kids_of(&doc, top).len(), fields.len());
    let next_key = at(&doc, catalog, "StructTreeRoot/ParentTreeNextKey");
    assert_eq!(next_key.as_i64().unwrap(), fields.len() as i64);
    let page = doc.get_dictionary((3, 0)).unwrap();
    assert_eq!(name_at(&doc, page, "Tabs"), b"S");
}

#[test]
fn an_untagged_base_stays_untagged() {
    let out = stamp(
        build_base_pdf(1),
        &all_four_fields(),
        &StampOptions::default(),
    )
    .expect("stamp ok");
    assert!(
        out.warnings.is_empty(),
        "an untagged base is no loss to warn of"
    );
    let (doc, _, widgets) = stamped(&all_four_fields());
    assert!(doc.catalog().unwrap().get(b"StructTreeRoot").is_err());
    assert!(widgets.values().all(|w| w.get(b"StructParent").is_err()));
}

/// A tagged base whose `Document` element holds two `P` kids, reshaped by
/// `edit(doc, root, document, [p1, p2])` and saved with a classic xref.
fn reshaped_tagged_base(
    edit: impl FnOnce(&mut Document, ObjectId, ObjectId, [ObjectId; 2]),
) -> Vec<u8> {
    let mut doc = Document::load_mem(&BasePdf::letter(1).tagged().build()).unwrap();
    let root = id_at(&doc, doc.catalog().unwrap(), "StructTreeRoot");
    let top = id_at(&doc, doc.get_dictionary(root).unwrap(), "K");
    let page = (3, 0);
    let ps = [0, 1].map(|mcid| {
        doc.add_object(dictionary! {
            "Type" => "StructElem", "S" => "P", "P" => top, "Pg" => page, "K" => mcid,
        })
    });
    doc.get_dictionary_mut(top)
        .unwrap()
        .set("K", ps.map(Object::Reference).to_vec());
    doc.get_dictionary_mut(root).unwrap().set(
        "ParentTree",
        dictionary! { "Nums" => vec![0.into(), ps.map(Object::Reference).to_vec().into()] },
    );
    doc.get_dictionary_mut(root)
        .unwrap()
        .set("ParentTreeNextKey", 1);
    edit(&mut doc, root, top, ps);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

fn kids_of(doc: &Document, id: ObjectId) -> &[Object] {
    at(doc, doc.get_dictionary(id).unwrap(), "K")
        .as_array()
        .unwrap()
}

#[test]
fn a_next_key_past_a_pdf_integer_is_refused() {
    let base = reshaped_tagged_base(|doc, root, _, _| {
        doc.get_dictionary_mut(root)
            .unwrap()
            .set("ParentTreeNextKey", 4_294_967_295_i64);
    });
    let e = stamp(base, &all_four_fields(), &StampOptions::default()).expect_err("refused");
    assert_eq!(e.code, "pdf::struct_tree");
}

#[test]
fn a_root_of_several_elements_takes_the_form_elements_itself() {
    let mut root_id = (0, 0);
    let base = reshaped_tagged_base(|doc, root, _, ps| {
        root_id = root;
        doc.get_dictionary_mut(root)
            .unwrap()
            .set("K", ps.map(Object::Reference).to_vec());
    });
    let fields = all_four_fields();
    let doc = stamp_plain(base, &fields);
    let forms = form_elements_by_widget(&doc);
    assert_eq!(forms.len(), fields.len());
    for (_, form) in &forms {
        assert_eq!(id_at(&doc, form, "P"), root_id);
    }
    assert_eq!(kids_of(&doc, root_id).len(), 2 + fields.len());
}

#[test]
fn a_top_element_of_one_kid_keeps_it_first_among_the_form_elements() {
    let (mut top_id, mut first) = ((0, 0), (0, 0));
    let base = reshaped_tagged_base(|doc, _, top, [p1, _]| {
        (top_id, first) = (top, p1);
        doc.get_dictionary_mut(top).unwrap().set("K", p1);
    });
    let fields = all_four_fields();
    let doc = stamp_plain(base, &fields);
    let forms = form_elements_by_widget(&doc);
    assert_eq!(forms.len(), fields.len());
    let kids = kids_of(&doc, top_id);
    assert_eq!(kids.len(), 1 + fields.len());
    assert_eq!(kids[0].as_reference().unwrap(), first);
    for (_, form) in &forms {
        assert_eq!(id_at(&doc, form, "P"), top_id);
    }
}

#[test]
fn a_parent_tree_of_kids_is_left_as_written_and_its_widgets_untagged() {
    let mut root_id = (0, 0);
    let base = reshaped_tagged_base(|doc, root, _, _| {
        root_id = root;
        let nums = at(doc, doc.get_dictionary(root).unwrap(), "ParentTree/Nums").clone();
        let leaf = doc.add_object(dictionary! {
            "Limits" => vec![0.into(), 0.into()], "Nums" => nums,
        });
        doc.get_dictionary_mut(root)
            .unwrap()
            .set("ParentTree", dictionary! { "Kids" => vec![leaf.into()] });
    });
    let before = Document::load_mem(&base).unwrap();
    assert_eq!(untagged_warnings(base.clone()), ["pdf::widgets_untagged"]);
    let (doc, _, widgets) = stamped_on(base, &all_four_fields());
    assert_eq!(
        doc.get_dictionary(root_id).unwrap(),
        before.get_dictionary(root_id).unwrap()
    );
    assert!(widgets.values().all(|w| w.get(b"StructParent").is_err()));
}

#[test]
fn a_top_element_whose_kids_are_an_object_of_their_own_leaves_its_widgets_untagged() {
    let base = reshaped_tagged_base(|doc, _, top, ps| {
        let kids = doc.add_object(ps.map(Object::Reference).to_vec());
        doc.get_dictionary_mut(top).unwrap().set("K", kids);
    });
    assert_eq!(untagged_warnings(base.clone()), ["pdf::widgets_untagged"]);
    let (_, _, widgets) = stamped_on(base, &all_four_fields());
    assert!(widgets.values().all(|w| w.get(b"StructParent").is_err()));
}

/// The codes of the warnings stamping every field kind onto `base` raises.
fn untagged_warnings(base: Vec<u8>) -> Vec<String> {
    stamp(base, &all_four_fields(), &StampOptions::default())
        .expect("stamp ok")
        .warnings
        .into_iter()
        .filter_map(|w| w.code)
        .collect()
}
