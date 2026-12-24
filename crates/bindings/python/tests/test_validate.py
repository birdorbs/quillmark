"""Marshalling tests for quill.validate and the seed verbs.

The diagnostic set and the seed layering rules are core's: `validate`'s
decision matrix lives in `crates/quillmark/tests/validate_test.rs`, the seed
semantics in `core/src/quill/seed/tests.rs`. What is pyo3's is the crossing:
each verb returns the right Python shape, and an error keeps its `code`.
"""

import json
import pytest

from quillmark import Document, Quill

from conftest import field

QUILL_YAML_CONTENT = """quill:
  name: py_validate_smoke
  version: "1.0.0"
  backend: typst
  description: Python validate smoke test

schema:
  main:
    fields:
      title:
        type: text
      count:
        type: integer
      byline:
        type: text

  note:
    fields:
      prose:
        type: text
        default: TBD
      tag:
        type: text
"""


def make_quill(tmp_path, yaml_content=QUILL_YAML_CONTENT):
    """Write a minimal quill directory and load it (engine-free)."""
    quill_dir = tmp_path / "quill"
    quill_dir.mkdir()
    (quill_dir / "Quill.yaml").write_text(yaml_content)
    return Quill.from_path(quill_dir)


def _md(*lines):
    fields = "".join(f"{line}\n" for line in lines)
    return f"~~~card-yaml\n$quill: py_validate_smoke\n$kind: main\n{fields}~~~\n"


def test_validate_forwards_type_mismatch(tmp_path):
    """A bad type surfaces with its code, path and hint, as JSON-serializable dicts."""
    quill = make_quill(tmp_path)
    doc = Document.parse(_md('title: "Hello"', 'count: "not-a-number"'))

    diags = quill.validate(doc)
    mismatch = next(d for d in diags if d.get("code") == "validation::type_mismatch")
    assert mismatch["path"] == "main.count"
    assert mismatch.get("hint")
    assert json.loads(json.dumps(diags)) == diags


def test_seed_main_and_card(tmp_path):
    """seed_main / seed_card return per-card seeds (the Document.main / cards
    dict shape), each committing no field; seed_card is None for an unknown
    kind."""
    quill = make_quill(tmp_path)

    main = quill.seed_main()
    assert main["kind"] == "main"
    assert main["payload_items"] == []

    note = quill.seed_card("note")
    assert note["kind"] == "note"
    assert note["payload_items"] == []
    assert quill.seed_card("missing") is None


BOUND_QUILL_YAML = """quill:
  name: py_bound_smoke
  version: "1.0.0"
  backend: typst
  description: Python bound-door smoke test

schema:
  main:
    fields:
      subject:
        type: richtext
      note:
        type: text
        shape: lines
"""


def _bound_md(*lines):
    fields = "".join(f"{line}\n" for line in lines)
    return f"~~~card-yaml\n$quill: py_bound_smoke\n$kind: main\n{fields}~~~\n\nBody.\n"


def test_parse_lands_both_codecs_at_rest(tmp_path):
    """The bound door's crossing: a richtext field arrives as the canonical
    content dict, a text one as plain content holding its literal, and warnings ride the
    same `doc.warnings` carrier a `Document.parse` uses."""
    quill = make_quill(tmp_path, BOUND_QUILL_YAML)
    doc = quill.parse(_bound_md("subject: Q3 **results**", "note: 'a *literal* line'"))

    assert doc.warnings == []
    assert isinstance(field(doc.main, "subject"), dict), "richtext rests as the corpus"
    note = field(doc.main, "note")
    assert note["codec"] == "plain", "text rests as plain content"
    assert note["text"] == "a *literal* line", "plain content holds the literal"


def test_conform_converges_a_transported_document(tmp_path):
    """conform is the same walk on a document that arrived any other way: it
    returns a list, converges to the bound door's bytes, and is idempotent."""
    quill = make_quill(tmp_path, BOUND_QUILL_YAML)
    md = _bound_md("subject: Q3 **results**", "note: 'a *literal* line'")
    doc = Document.parse(md)

    assert quill.conform(doc) == []
    assert doc.to_stored() == quill.parse(md).to_stored()
    assert quill.conform(doc) == []


def test_the_wrong_quill_raises_before_any_mutation(tmp_path):
    """Nothing conforms under the wrong schema, through either verb."""
    from quillmark import QuillmarkError

    quill = make_quill(tmp_path, BOUND_QUILL_YAML)
    md = "~~~card-yaml\n$quill: other_quill\n$kind: main\nsubject: hi\n~~~\n\nBody.\n"

    with pytest.raises(QuillmarkError) as excinfo:
        quill.parse(md)
    assert excinfo.value.diagnostics[0].code == "quill::name_mismatch"

    doc = Document.parse(md)
    before = doc.to_stored()
    with pytest.raises(QuillmarkError):
        quill.conform(doc)
    assert doc.to_stored() == before
