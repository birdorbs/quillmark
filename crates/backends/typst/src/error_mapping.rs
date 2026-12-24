//! Translates Typst diagnostics into Quillmark
//! [`Diagnostic`] values.

use crate::world::QuillWorld;
use quillmark_core::error::{Diagnostic, Location, Severity};
use quillmark_core::quill::PLATE_PATH_KEY;
use typst::World;
use typst::diag::SourceDiagnostic;
use typst::syntax::{DiagSpan, FileId, RootedPath, VirtualPath, VirtualRoot};

pub(crate) fn map_typst_errors(errors: &[SourceDiagnostic], world: &QuillWorld) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for error in errors {
        let diag = map_single_diagnostic(error, world);
        // A field's warnings share its path, so one per dropped block reads alike.
        if diag.location.is_some() || diag.path.is_none() || !out.contains(&diag) {
            out.push(diag);
        }
    }
    out
}

fn map_single_diagnostic(error: &SourceDiagnostic, world: &QuillWorld) -> Diagnostic {
    let severity = match error.severity {
        typst::diag::Severity::Error => Severity::Error,
        typst::diag::Severity::Warning => Severity::Warning,
    };

    let field = world.field_at(error.span);
    let location = match helper_call_site(error) {
        Some(span) => resolve_span_to_location(span, world),
        // A field's generated ink is no place the author can open: its path is.
        None if field.is_some() => None,
        None => resolve_span_to_location(error.span, world),
    };

    let hint = excluded_hint(&error.message, error.span, world)
        .or_else(|| error.hints.first().map(|h| h.v.to_string()))
        .or_else(|| rooted_path_hint(&error.message, error.span, world))
        .or_else(|| path_key_hint(&error.message))
        .or_else(|| font_family_hint(&error.message, world))
        .or_else(|| field.and_then(|_| in_paragraph_hint(&error.message)));

    let mut diag = Diagnostic::new(severity, error.message.to_string());
    let code = if is_syntax_error(error, world) {
        "typst::compile"
    } else {
        classify(&error.message)
    };
    diag.code = Some(code.to_string());
    diag.location = location;
    diag.path = field.map(str::to_string);
    diag.hint = hint;
    if let Some(spec) = missing_package(&error.message) {
        diag.hint = Some(format!(
            "a quill reaches only the packages under its `packages/`: vendor `{spec}` there"
        ));
        diag = diag.with_arg("package", spec.into());
    }
    diag
}

/// An error raised inside the helper's generated source points at a file the
/// author neither wrote nor can open: the innermost call outside the helper is
/// the call site that passed the bad argument.
fn helper_call_site(error: &SourceDiagnostic) -> Option<DiagSpan> {
    if !is_helper(error.span.id()?) {
        return None;
    }
    error
        .trace
        .iter()
        .map(|point| DiagSpan::from(point.span))
        .find(|span| span.id().is_some_and(|id| !is_helper(id)))
}

fn is_helper(file: FileId) -> bool {
    matches!(file.root(), VirtualRoot::Package(spec)
        if spec.namespace == crate::helper::HELPER_NAMESPACE
            && spec.name == crate::helper::HELPER_NAME)
}

const FILE_NOT_FOUND: &str = "file not found (searched at ";
const PACKAGE_NOT_FOUND: &str = "package not found (searched for ";

/// The spec of a package the quill does not vendor, as the import names it:
/// `@preview/name:1.0.0`.
fn missing_package(message: &str) -> Option<&str> {
    message.strip_prefix(PACKAGE_NOT_FOUND)?.strip_suffix(')')
}

/// A searched path `quill.exclude` leaves out of the quill: the file may sit
/// in the quill's directory, and the pattern is why the plate cannot read it.
fn excluded_hint(message: &str, span: DiagSpan, world: &QuillWorld) -> Option<String> {
    let searched = message.strip_prefix(FILE_NOT_FOUND)?.strip_suffix(')')?;
    if !matches!(span.id()?.root(), VirtualRoot::Project) {
        return None;
    }
    let pattern = world.exclude().pattern_excluding(searched, false)?;
    Some(format!(
        "`{searched}` is left out of the quill by the quill.exclude pattern `{pattern}` in \
         Quill.yaml: remove the pattern, or add `!{searched}` after it, to include it"
    ))
}

/// The searched path past the naming module's directory, rooted, offered only
/// where the world loads a file at it. A bare `assets/x` in `tpl/` and a rooted
/// `/tpl/assets/x` search the same path, so the hint states what the quill root
/// holds, which is true of either spelling.
fn rooted_path_hint(message: &str, span: DiagSpan, world: &QuillWorld) -> Option<String> {
    let searched = message.strip_prefix(FILE_NOT_FOUND)?.strip_suffix(')')?;
    let file = span.id()?;
    if !matches!(file.root(), VirtualRoot::Project) {
        return None;
    }
    let dir = file.vpath().parent().filter(|dir| !dir.is_root())?;
    let rest = searched
        .strip_prefix(dir.get_without_slash())?
        .strip_prefix('/')?;
    let rooted = FileId::new(RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new(rest).ok()?,
    ));
    (world.source(rooted).is_ok() || world.file(rooted).is_ok()).then(|| {
        let rooted = rooted.vpath().get_with_slash();
        format!(
            "the quill root holds `{rooted}`; a path without a leading `/` resolves \
             from the directory of the file naming it"
        )
    })
}

/// Spreading a typed dictionary of plate data passes its `$path` as a named
/// argument.
fn path_key_hint(message: &str) -> Option<String> {
    let key = message.strip_prefix("unexpected argument: ")?;
    (key == PLATE_PATH_KEY).then(|| {
        format!(
            "a typed dictionary of plate data carries `{PLATE_PATH_KEY}`, its address: give \
             the function a sink parameter such as `..rest` to take it, or spread a copy \
             after `.remove(\"{PLATE_PATH_KEY}\")`"
        )
    })
}

/// The families the plate can name, beside Typst's warning naming one it
/// cannot.
fn font_family_hint(message: &str, world: &QuillWorld) -> Option<String> {
    let held = &world.families().held;
    (message.starts_with("unknown font family: ") && !held.is_empty()).then(|| {
        let named: Vec<String> = held.iter().map(|f| format!("`{f}`")).collect();
        format!(
            "the families this quill's plate can name are {}: name one of those, or add a \
             font file of the family to the quill",
            named.join(", ")
        )
    })
}

/// Typst drops a block set inside a paragraph, and warns on the block rather
/// than on the plate line that wrapped it.
fn in_paragraph_hint(message: &str) -> Option<String> {
    message
        .ends_with(" may not occur inside of a paragraph and was ignored")
        .then(|| {
            "The plate prints this field inside a paragraph, such as `par(..)`, which holds no \
             list, table or other block. Print the field on its own, and style its paragraphs \
             with `set par(..)`."
                .to_string()
        })
}

/// Whether the parser raised `error`: it spells an unexpected token
/// `expected <a>, found <b>`, as [`is_type_error`]'s casts do.
fn is_syntax_error(error: &SourceDiagnostic, world: &QuillWorld) -> bool {
    let Some(source) = error.span.id().and_then(|id| world.source(id).ok()) else {
        return false;
    };
    source.root().diagnosis().errors
        && source
            .root()
            .errors_and_warnings()
            .0
            .iter()
            .any(|e| e.span == error.span && e.message == error.message)
}

/// Typst renders a type mismatch two ways: the cast machinery's
/// `expected <a>, found <b>`, and the operand families of its `ops` module.
fn is_type_error(message: &str) -> bool {
    const OPERAND_MISMATCH: &[&str] = &[
        "cannot add ",
        "cannot apply ",
        "cannot compare ",
        "cannot divide ",
        "cannot join ",
        "cannot multiply ",
        "cannot subtract ",
    ];

    (message.starts_with("expected ") && message.contains(", found "))
        || OPERAND_MISMATCH.iter().any(|p| message.starts_with(p))
}

/// Typst has no error codes, so one is minted from the message's *shape*. The
/// set is closed: an unrecognized message takes `typst::compile` rather than a
/// code spelled by the message itself, which would carry author-supplied text
/// into a routing key and leave that key unbounded.
fn classify(message: &str) -> &'static str {
    if message.starts_with(FILE_NOT_FOUND) {
        "typst::file_not_found"
    } else if message.starts_with(PACKAGE_NOT_FOUND) {
        "typst::package_not_found"
    } else if message.starts_with("unknown variable: ") {
        "typst::unknown_variable"
    } else if is_type_error(message) {
        "typst::type_error"
    } else {
        "typst::compile"
    }
}

pub(crate) fn resolve_span_to_location(
    span: typst::syntax::DiagSpan,
    world: &QuillWorld,
) -> Option<Location> {
    use typst::WorldExt;

    // A diagnostic from an injected helper or vendored package reports
    // coordinates in that file, not the plate. Detached spans fall back to main.
    let source_id = span.id().unwrap_or_else(|| world.main());
    let source = world.source(source_id).ok()?;
    let range = world.range(span)?;

    let (line, column) = line_and_column(source.text(), range.start);

    Some(Location::new(
        world.display_path(source_id),
        line as u32,
        column as u32,
    ))
}

/// 1-indexed line and column of `offset` in `text`. The column counts
/// *characters*, which is what an editor jumps to: over bytes, every multi-byte
/// glyph earlier on the line would inflate it.
fn line_and_column(text: &str, offset: usize) -> (usize, usize) {
    let prefix = &text[..offset];
    let line_start = prefix.rfind('\n').map_or(0, |pos| pos + 1);
    (
        prefix.matches('\n').count() + 1,
        prefix[line_start..].chars().count() + 1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TypstBackend;
    use quillmark_core::session::LiveSession;
    use quillmark_core::{
        quill::{CalendarDate, FileTreeNode, Quill},
        types::{OutputFormat, RenderOptions},
    };
    use typst::diag::SourceDiagnostic;
    use typst::syntax::Span;

    fn test_date() -> CalendarDate {
        CalendarDate::new(2026, 3, 14).expect("a calendar day")
    }

    fn walk_fixture() -> FileTreeNode {
        quillmark::tree_from_path(quillmark_fixtures::quills_path("sample_memo"))
            .expect("walk fixture")
    }

    fn fixture_world() -> QuillWorld {
        let source = Quill::from_tree(walk_fixture()).expect("load source");
        let plate = crate::read_plate(&source).expect("plate");
        QuillWorld::new(&source, &plate, &crate::FontLibrary::default()).expect("create world")
    }

    /// The fixture's `typst.plate_file: plate.typ` makes the backend read this.
    fn source_with_plate(plate: &str) -> Quill {
        let mut tree = walk_fixture();
        if let FileTreeNode::Directory { files } = &mut tree {
            files.insert(
                "plate.typ".to_string(),
                FileTreeNode::File {
                    contents: plate.as_bytes().to_vec(),
                },
            );
        }
        Quill::from_tree(tree).expect("load source")
    }

    /// The diagnostics of a plate that fails at open or at render.
    fn failure_diagnostics(
        source: &Quill,
        expectation: &str,
    ) -> Vec<quillmark_core::error::Diagnostic> {
        match LiveSession::open_data(
            &TypstBackend::default(),
            source,
            &serde_json::json!({}),
            test_date(),
            quillmark_core::attachment::Attachments::new(),
        ) {
            Ok(session) => session
                .render(&RenderOptions::default().with_output_format(OutputFormat::PDF))
                .expect_err(expectation)
                .into_diagnostics(),
            Err(err) => err.into_diagnostics(),
        }
    }

    /// Messages Typst 0.15.1 emits, taken from a compile of each case.
    const REAL_MESSAGES: &[(&str, &str)] = &[
        (
            "file not found (searched at assets/marc.png)",
            "typst::file_not_found",
        ),
        (
            "file not found (searched at https:/example.com/x.png)",
            "typst::file_not_found",
        ),
        (
            "package not found (searched for @preview/cetz:0.4.2)",
            "typst::package_not_found",
        ),
        ("unknown variable: general", "typst::unknown_variable"),
        ("cannot add integer and string", "typst::type_error"),
        ("expected length, found string", "typst::type_error"),
        ("cannot apply 'not' to integer", "typst::type_error"),
        ("unclosed delimiter", "typst::compile"),
        ("expected expression", "typst::compile"),
        ("unknown font family: nosuchfontfamily", "typst::compile"),
    ];

    /// The table, and the property the code exists for: a routing key a
    /// consumer can match and a string table can hold, carrying none of the
    /// message it came from — the two `file not found` rows differ only in an
    /// author-supplied path and share their code.
    #[test]
    fn every_message_takes_a_slug_from_the_closed_set_carrying_none_of_itself() {
        for (message, code) in REAL_MESSAGES {
            assert_eq!(&classify(message), code, "classifying {message:?}");
            let slug = code.strip_prefix("typst::").expect("namespaced");
            assert!(
                !slug.is_empty() && slug.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "`{code}` is not a snake_case slug"
            );
            assert!(
                !code.contains(message),
                "`{code}` carries the message it was minted from"
            );
        }
    }

    #[test]
    fn columns_count_characters_not_bytes() {
        let text = "#let café = 1\n#(café + x)\n";
        assert_eq!(line_and_column(text, 0), (1, 1));
        // `x` on line 2: nine characters precede it, ten bytes.
        assert_eq!(
            line_and_column(text, text.find(" x)").unwrap() + 1),
            (2, 10)
        );
    }

    #[test]
    fn unresolvable_span_keeps_existing_typst_hint() {
        let world = fixture_world();

        let diag = SourceDiagnostic::error(Span::detached(), "unexpected closing bracket")
            .with_hint("try using a backslash escape: \\]");
        let mapped = map_single_diagnostic(&diag, &world);

        assert!(mapped.location.is_none());
        assert_eq!(
            mapped.hint.as_deref(),
            Some("try using a backslash escape: \\]"),
            "an existing Typst hint must not be overwritten"
        );
    }

    /// The closed set holds against a real compile, not only against the
    /// message table: Typst spells the path it searched into the message, and
    /// the code stays the shape's.
    #[test]
    fn a_missing_file_codes_by_shape_through_a_compile() {
        let source = source_with_plate(
            "#set page(width: 200pt, height: 200pt)\n#image(\"assets/marc.png\")\n",
        );

        let diags = failure_diagnostics(&source, "a missing image should fail to compile");

        let diag = diags
            .iter()
            .find(|d| d.message.starts_with("file not found"))
            .expect("expected a file-not-found diagnostic");

        assert_eq!(diag.code.as_deref(), Some("typst::file_not_found"));
        assert!(
            diag.message.contains("assets/marc.png"),
            "the searched path stays in the message: {}",
            diag.message
        );
    }

    /// The parser's message has the shape of a cast's.
    #[test]
    fn a_syntax_error_is_not_coded_as_a_type_error() {
        let diags = failure_diagnostics(&source_with_plate("#let 5 = 3\n"), "a syntax error");
        let diag = &diags[0];
        assert!(is_type_error(&diag.message), "{}", diag.message);
        assert_eq!(diag.code.as_deref(), Some("typst::compile"));
    }

    /// Typst reads a package's manifest before any of its files, so without
    /// the world's answer the compile names only `typst.toml`.
    #[test]
    fn an_unvendored_package_names_its_spec() {
        let source = source_with_plate("#import \"@preview/cetz:0.4.2\": canvas\n");

        let diags = failure_diagnostics(&source, "an unvendored package should fail to compile");

        let diag = diags
            .iter()
            .find(|d| d.code.as_deref() == Some("typst::package_not_found"))
            .unwrap_or_else(|| panic!("no typst::package_not_found: {diags:?}"));
        assert_eq!(
            diag.args.get("package"),
            Some(&serde_json::json!("@preview/cetz:0.4.2"))
        );
        let row = include_str!("../../../../prose/references/diagnostic-codes.md")
            .lines()
            .find(|l| l.starts_with("| `typst::package_not_found` |"))
            .expect("an args row for typst::package_not_found");
        let keys: Vec<String> = diag.args.keys().map(|k| format!("`{k}`")).collect();
        assert_eq!(
            row.split('|').nth(2).map(str::trim),
            Some(keys.join(", ").as_str())
        );
        assert_eq!(
            diag.location.as_ref().map(|l| (l.file.as_str(), l.line)),
            Some(("plate.typ", 1))
        );
    }

    #[test]
    fn a_file_quill_exclude_leaves_out_says_so() {
        let mut tree = walk_fixture();
        let yaml = String::from_utf8(tree.get_file("Quill.yaml").unwrap().to_vec())
            .unwrap()
            .replacen("quill:\n", "quill:\n  exclude: [\"*.png\"]\n", 1);
        tree.insert(
            "Quill.yaml",
            FileTreeNode::File {
                contents: yaml.into_bytes(),
            },
        )
        .unwrap();
        tree.insert(
            "plate.typ",
            FileTreeNode::File {
                contents: b"#image(\"assets/seal.png\")\n".to_vec(),
            },
        )
        .unwrap();
        tree.insert(
            "assets/seal.png",
            FileTreeNode::File {
                contents: b"png".to_vec(),
            },
        )
        .unwrap();
        let source = Quill::from_tree(tree).expect("load source");

        let diags = failure_diagnostics(&source, "an excluded image should fail to compile");
        let diag = diags
            .iter()
            .find(|d| d.code.as_deref() == Some("typst::file_not_found"))
            .expect("expected a file-not-found diagnostic");
        let hint = diag.hint.as_deref().unwrap_or_default();
        assert!(hint.contains("`*.png`"), "{hint}");
    }

    #[test]
    fn a_helper_assert_locates_at_the_plate_call() {
        let source = source_with_plate(
            "#import \"@local/quillmark-helper:0.2.0\" as qm\n\n#qm.ink(qm.data, \"no_such_field\")\n",
        );
        let diags = failure_diagnostics(&source, "an unknown ink address should fail to compile");
        let location = diags[0].location.as_ref().expect("a located diagnostic");
        assert_eq!((location.file.as_str(), location.line), ("plate.typ", 3));
    }

    #[test]
    fn an_unknown_font_family_names_the_families_the_plate_can() {
        let source = source_with_plate("#text(font: \"No Such Family\")[x]\n");
        let session = LiveSession::open_data(
            &TypstBackend::default(),
            &source,
            &serde_json::json!({}),
            test_date(),
            quillmark_core::attachment::Attachments::new(),
        )
        .expect("the plate compiles");
        let diag = session
            .warnings()
            .iter()
            .find(|d| d.message == "unknown font family: no such family")
            .expect("Typst warns of the family");
        let hint = diag.hint.as_deref().unwrap_or_default();
        for family in &fixture_world().families().held {
            assert!(hint.contains(&format!("`{family}`")), "{hint}");
        }
    }

    const EVAL_ERROR_PLATE: &str =
        "#set page(width: 400pt, height: 300pt)\n#eval(\"#general\", mode: \"markup\")\n";

    #[test]
    fn resolvable_eval_error_is_unchanged() {
        let source = source_with_plate(EVAL_ERROR_PLATE);

        // Compilation happens during `open`, so the error may surface there.
        let diags = failure_diagnostics(&source, "eval of `#general` should fail to compile");
        assert!(
            !diags.is_empty(),
            "compilation error must carry diagnostics"
        );

        let diag = diags
            .iter()
            .find(|d| d.message.contains("unknown variable: general"))
            .expect("expected the `unknown variable: general` diagnostic");

        assert!(
            diag.location.is_some(),
            "this eval error resolves to the call site; expected a location, got None"
        );
    }
}
