"""Tests for the typed field surface: `quill.writer(doc)` writes,
`quill.reader(doc)` reads, both against the quill's schema. The quill-free
mutator surface is `test_document.py`."""

import pytest
from quillmark import Document, Quill, QuillmarkError

from conftest import (
    field,
    has_field,
    raises_edit_code,
    richtext_quill,
    status_report_quill,
)


def test_writer_set_all_reports_every_unknown_field():
    """set_all is all-or-nothing and reports one diagnostic per undeclared name:
    externally-sourced keys surface every violation at once."""
    quill = status_report_quill()
    doc = Document("status_report@0.2.0")
    with raises_edit_code("edit::unknown_field") as exc_info:
        quill.writer(doc).set_all({"project": "ok", "stray1": "x", "stray2": "y"})
    paths = [d.path for d in exc_info.value.diagnostics]
    assert "document.stray1" in paths and "document.stray2" in paths
    assert not has_field(doc.document_card, "project")


def test_every_mutator_verb_anchors_its_diagnostic_at_one_doc_path():
    """One rooted anchor per refusal, whichever verb refused, so a consumer
    routes on `path` without knowing which one did. `add_card` is the exception
    it names: the card is committed before it joins the document, so it has no
    slot to anchor in and its bundle keys the bare `$kind`."""
    quill = status_report_quill()
    doc = Document("status_report@0.2.0")
    writer = quill.writer(doc)
    writer.add_card("milestone", {"title": "Basho"})

    def path_of(call):
        with pytest.raises(QuillmarkError) as excinfo:
            call()
        return excinfo.value.diagnostics[0].path

    cases = [
        ("set", lambda: writer.set("stray", "x"), "document.stray"),
        ("set_all", lambda: writer.set_all({"stray": "x"}), "document.stray"),
        ("set card=", lambda: writer.set("stray", "x", card=0), "cards.milestone[0].stray"),
        ("add_card", lambda: writer.add_card("milestone", {}, at=99), "$kind"),
        ("move_card", lambda: doc.move_card(9, 0), "cards[9]"),
    ]
    for verb, call, expected in cases:
        assert path_of(call) == expected, verb


def test_writer_add_card_transactional_and_positioned():
    """add_card fuses make + typed commit + insert at `at=`; a refusal leaves
    the doc untouched."""
    quill = status_report_quill()
    doc = Document("status_report@0.2.0")
    ed = quill.writer(doc)
    first = ed.add_card("milestone", {"title": "First"}, "A milestone body.")
    ed.add_card("milestone", {"title": "Second"}, at=0)
    assert [c["title"]["text"] for c in doc.cards] == ["Second", "First"]
    assert first == {"id": doc.cards[1]["id"], "warnings": []}
    with raises_edit_code("edit::unknown_field"):
        ed.add_card("milestone", {"stray": "x"})
    with raises_edit_code("edit::index_out_of_range"):
        ed.add_card("milestone", {"title": "x"}, at=99)
    assert len(doc.cards) == 2


def test_card_selector_targets_the_composable_card_on_both_lanes():
    """`card=i` reads and writes through the kind's schema, and an index
    addressing no card raises on either lane."""
    quill = status_report_quill()
    doc = Document("status_report@0.2.0")
    ed = quill.writer(doc)
    ed.add_card("milestone", {"title": "Door frame"}, "A milestone body.")
    v = quill.reader(doc)

    assert doc.card(0) == doc.cards[0]
    assert v.get("title", card=0) == "Door frame"
    assert doc.to_markdown_at(card=0) == "A milestone body."

    ed.set("title", "Rehearsal", card=0)
    assert doc.cards[0]["title"]["text"] == "Rehearsal"
    assert v.get("title", card=0) == "Rehearsal"

    with raises_edit_code("edit::unknown_field"):
        v.get("stray", card=0)
    with raises_edit_code("edit::index_out_of_range"):
        ed.set("title", "x", card=9)
    with raises_edit_code("edit::index_out_of_range"):
        v.get("title", card=9)


def test_writer_revise_document():
    """revise_document replaces the document from markdown, conforms it, and
    returns the warnings, clearing the load's; a foreign `$quill` raises and
    changes nothing."""
    quill = richtext_quill()
    doc = quill.parse("~~~yaml\n$quill: staff_profile@0.1.0\n~~~\n\n<span>Body.</span>\n")
    assert [d.code for d in doc.warnings] == ["parse::dropped_construct"]
    w = quill.writer(doc)
    w.revise("make it **bold**", "bio")
    receipt = w.revise_document(
        "~~~yaml\n$quill: staff_profile@0.1.0\nbio: make it <kbd>**bold**</kbd>\n~~~\n\nBody.\n"
    )
    assert sorted(receipt) == ["dropped_anchors", "from", "warnings"]
    assert (receipt["dropped_anchors"], receipt["from"]) == ([], [])
    (dropped,) = receipt["warnings"]
    assert (dropped.code, dropped.path) == ("parse::dropped_construct", "document.bio")
    assert quill.reader(doc).get("bio") == "make it **bold**"
    assert doc.warnings == []
    before = doc.to_markdown()
    with pytest.raises(QuillmarkError):
        w.revise_document("~~~yaml\n$quill: other\n~~~\n")
    assert doc.to_markdown() == before


def test_a_stale_base_hash_refuses_naming_the_hash_now():
    """A revise or a document revise lands under the hash now and refuses a
    stale one, naming the hash now and writing nothing."""
    quill = richtext_quill()
    doc = quill.parse("~~~yaml\n$quill: staff_profile@0.1.0\n~~~\n\nAlpha.\n\nBeta.\n")
    w = quill.writer(doc)
    read, hash, body_hash = doc.to_markdown(), w.hash(), w.hash_at()
    assert body_hash == doc.hash_at()
    landed = w.revise("Alpha, edited.\n\nBeta.", base_hash=body_hash)
    held = doc.to_stored()
    with raises_edit_code("edit::stale_base") as exc_info:
        w.revise("Alpha.\n\nBeta, mine.", base_hash=body_hash)
    assert exc_info.value.diagnostics[0].args == {"current": landed["hash"]}
    with raises_edit_code("edit::stale_base"):
        w.revise_document(read, base_hash=hash)
    assert doc.to_stored() == held
    w.revise_document(doc.to_markdown().replace("Beta.", "Beta, rewritten."), base_hash=w.hash())
    assert doc.to_markdown().endswith("Alpha, edited.\n\nBeta, rewritten.\n")
    with pytest.raises(TypeError):
        w.revise("x", base_content=doc.read())
    with pytest.raises(TypeError):
        w.revise_document(read, base_stored=held)


def test_a_dropped_anchor_is_named_and_reattached_where_its_text_is_found_once():
    """Each revise receipt names the anchors it dropped; anchor_contexts reads
    the selector a host keeps, and reattach places it again under the exact
    rule, or reports it orphaned."""
    quill = richtext_quill()
    doc = quill.parse("~~~yaml\n$quill: staff_profile@0.1.0\n~~~\n\nThe committee met on Monday to plan.\n")
    doc.apply({"steps": [{"anchor": {"id": "m1", "start": 14, "end": 27}}]})
    context = {
        "id": "m1",
        "path": "document.body",
        "card_id": None,
        "quote": "met on Monday",
        "prefix": "The committee ",
        "suffix": " to plan.",
    }
    assert doc.anchor_contexts() == [context]
    assert doc.anchor_context("m1") == context
    assert doc.anchor_context("nope") is None

    w = quill.writer(doc)
    receipt = w.revise("Nothing like it.\n\nAt all.")
    assert receipt["dropped_anchors"] == [context]
    assert doc.reattach([context], {"document.body": receipt["applied"]}) == {"reattached": [], "orphaned": [context]}

    receipt = w.revise_document("~~~yaml\n$quill: staff_profile@0.1.0\n~~~\n\nMinutes.\n\nThe committee met on Monday to plan.\n")
    assert receipt["dropped_anchors"] == []
    out = doc.reattach([context])
    assert out == {"reattached": [{**context, "prefix": "Minutes.\nThe committee "}], "orphaned": []}
    assert doc.reattach([context]) == {"reattached": out["reattached"], "orphaned": []}
    with pytest.raises(ValueError):
        doc.reattach([{**context, "path": "document.["}])


def test_reader_interprets_by_declared_type():
    """reader.get reads richtext as markdown, absence as None; an undeclared
    name raises."""
    quill = richtext_quill()
    doc = Document("staff_profile@0.1.0")
    w = quill.writer(doc)
    v = quill.reader(doc)
    assert v.get("bio") is None
    w.set("bio", "A **bold** intro.")
    assert w.document is doc and v.document is doc
    assert v.get("bio") == "A **bold** intro."
    with raises_edit_code("edit::unknown_field"):
        v.get("nope")


def test_reader_get_content_absence_unknown_and_non_content():
    """Absent → None; an undeclared name and a non-content type each raise."""
    quill = richtext_quill()
    assert quill.reader(Document("staff_profile@0.1.0")).get_content("bio") is None
    with raises_edit_code("edit::unknown_field"):
        quill.reader(Document("staff_profile@0.1.0")).get_content("nope")

    doc = Document("staff_profile@0.1.0")
    quill.writer(doc).set("department", "sales")
    # A declared type carrying no content answers from the schema, not the
    # payload: `department` holds a string and is still not content.
    with raises_edit_code("edit::field_not_content"):
        quill.reader(doc).get_content("department")


ELEMENT_QUILL_YAML = """quill:
  name: element_test
  version: 0.1.0
  backend: typst
  description: Content nested inside a composite field

typst:
  plate_file: plate.typ

schema:
  document:
    fields:
      recipients:
        type: array
        items:
          type: text
          shape: lines
      paragraphs:
        type: array
        items:
          type: richtext
          shape: blocks
      tags:
        type: array
        items:
          type: enum
          values: [x]
      rows:
        type: array
        items:
          type: object
          properties:
            notes:
              type: richtext
              shape: blocks

  note:
    fields:
      lines:
        type: array
        items:
          type: text
          shape: lines
"""


@pytest.fixture
def element_quill(tmp_path):
    """A quill declaring every content-bearing composite shape."""
    root = tmp_path / "element_test" / "0.1.0"
    root.mkdir(parents=True)
    (root / "Quill.yaml").write_text(ELEMENT_QUILL_YAML)
    (root / "plate.typ").write_text('#import "@local/quillmark-helper:0.2.0" as qm\n')
    return Quill.from_path(str(root))


def test_get_content_at_round_trips_an_elements_anchor_and_island_id(element_quill):
    """The nested Content read is the lossless one.

    An anchor and an island id ride read -> edit -> `set` intact, and the
    same loop through `get`, which projects to text, keeps the stored ones."""
    doc = Document("element_test@0.1.0")
    w = element_quill.writer(doc)
    v = element_quill.reader(doc)
    w.set("paragraphs", ["Plain", "Alpha ![pic](u) bold"])

    rt = v.get_content_at("paragraphs", [1])
    rt["anchors"] = [{"id": "c1", "start": 0, "end": 5}]
    rt["islands"][0]["id"] = "isl-7"  # off the positional mint, so a re-mint shows
    w.set("paragraphs", [v.get_content_at("paragraphs", [0]), rt])

    back = v.get_content_at("paragraphs", [1])
    assert back["anchors"] == [{"id": "c1", "start": 0, "end": 5}]
    assert back["islands"][0]["id"] == "isl-7"

    text = v.get("paragraphs")
    assert all(isinstance(t, str) for t in text)
    w.set("paragraphs", text)
    assert v.get_content_at("paragraphs", [1]) == back


def test_get_content_at_path_and_card_selector(element_quill):
    """`path` walks to the leaf's own codec, a path naming nothing stored reads
    None, a malformed step and a bare `str` are the argument's error, and
    `card=` addresses a composable card's schema."""
    doc = Document.parse(
        "~~~yaml\n$quill: element_test@0.1.0\n"
        "recipients: ['a *literal* line']\nparagraphs: ['A **bold** intro.', 3]\n"
        "tags: ['x']\nrows:\n  - {}\n  - notes: a *note*\n~~~\n"
    )
    element_quill.writer(doc).add_card("note", {"lines": ["a *b*"]})
    v = element_quill.reader(doc)
    assert v.get_content_at("recipients", [0])["text"] == "a *literal* line"
    assert v.get_content_at("paragraphs", [0])["text"] == "A bold intro."
    assert v.get_content_at("rows", [1, "notes"])["text"] == "a note"
    assert v.get_content_at("lines", [0], card=0)["text"] == "a *b*"
    assert v.get_content_at("rows", [0, "notes"]) is None
    assert v.get_content_at("recipients", [7]) is None
    with raises_edit_code("edit::field_not_content"):
        v.get_content_at("tags", [0])
    with raises_edit_code("edit::unknown_field"):
        v.get_content_at("rows", [1, "nope"])
    with raises_edit_code("edit::index_out_of_range"):
        v.get_content_at("lines", [0], card=9)
    with pytest.raises(QuillmarkError) as excinfo:
        v.get_content_at("paragraphs", [1])
    assert excinfo.value.diagnostics[0].path == "document.paragraphs[1]"
    with pytest.raises(ValueError, match=r"path\[0\]"):
        v.get_content_at("recipients", [None])
    # A bare str is a sequence of one-character keys, so it would read
    # `rows.n.o.t.e.s` and say nothing.
    with pytest.raises(ValueError, match=r"bare str"):
        v.get_content_at("rows", "notes")


def test_a_title_is_written_and_read_by_the_name_title(tmp_path):
    """A card's title is its own key in the card dict and answers to the field
    name `title` on every verb, the stale-write check included."""
    (tmp_path / "Quill.yaml").write_text(
        """
quill: { name: titled, version: "1.0.0", backend: typst, description: d }
typst: { plate_file: plate.typ }
schema:
  document: { title: { default: Untitled }, fields: {} }
  chapter: { title: { max: 40 }, fields: {} }
  formula: { fields: { title: { type: text } } }
"""
    )
    (tmp_path / "plate.typ").write_text("")
    quill = Quill.from_path(tmp_path)
    doc = quill.parse(
        "# My *Book*\n\n~~~yaml\n$quill: titled@1.0\n~~~\n\n# chapter :: The Long Night\n"
    )
    assert not doc.warnings
    chapter = doc.cards[0]
    writer, reader = quill.writer(doc), quill.reader(doc)
    assert (chapter["title"]["text"], chapter["payload_items"]) == ("The Long Night", [])
    assert reader.get("title") == "My *Book*"

    base = writer.hash_at("title", card=chapter["id"])
    writer.revise("The *Longest* Night", "title", card=chapter["id"], base_hash=base)
    with raises_edit_code("edit::stale_base"):
        writer.revise("Dawn", "title", card=chapter["id"], base_hash=base)
    writer.set("title", None)
    assert doc.document_card.get("title") is None

    seeded = quill.seed_card("chapter", {"$title": "Dawn"})
    doc.unchecked.insert_card(seeded)
    doc.unchecked.insert_card({"kind": "chapter", "title": "Dusk *again*"})
    lines = doc.to_markdown().splitlines()
    assert [line for line in lines if line.startswith("# ")] == [
        "# chapter :: The *Longest* Night",
        "# chapter :: Dawn",
        "# chapter :: Dusk *again*",
    ]

    source = "~~~yaml\n$quill: titled@1.0\n~~~\n\n# formula ::\n\n~~~yaml\ntitle: 2 * 3 * 4\n~~~\n"
    literal = quill.parse(source)
    assert literal.cards[0]["title"]["text"] == "2 * 3 * 4"
    assert "# formula :: 2 \\* 3 \\* 4" in literal.to_markdown()
    assert quill.parse(literal.to_markdown()) == literal
