"""Tests for the quill-free mutator surface: card structure, fields, `$ext`, and
the markdown a mutated document emits. Parse and storage transport is
`test_parse.py`; typed field I/O is `test_writer_reader.py`."""

import datetime

import pytest
from quillmark import Document, Quill

from conftest import (
    field,
    make_card,
    raises_edit_code,
    status_report_quill,
)


SIMPLE_MD = "# Hello\n\n~~~yaml\n$quill: test_quill\nauthor: Alice\n~~~\n\nBody text.\n"

MD_WITH_CARDS = """\
# Hello

~~~yaml
$quill: test_quill
~~~

Body.

# note ::

~~~yaml
foo: bar
~~~

Card one.

# summary ::

Card two.
"""


def test_remove_card_then_insert_card_round_trips_fields():
    """A card returned by remove_card feeds straight back into insert_card with
    its fields intact: the one-Card-shape contract. Exercises the explicit
    quill/ext=None keys the dict carries against `deny_unknown_fields`."""
    doc = Document.parse(SIMPLE_MD)
    doc.unchecked.insert_card(make_card("note", {"author": "Alice"}, "Body"))

    removed = doc.remove_card(0)
    # The returned dict carries explicit None for the absent $ entries.
    assert removed["quill"] is None
    assert field(removed, "author") == "Alice"

    doc.unchecked.insert_card(removed)  # must not raise (deny_unknown_fields accepts the shape)
    assert len(doc.cards) == 1
    assert doc.cards[0]["kind"] == "note"
    assert field(doc.cards[0], "author") == "Alice"  # field survived the round-trip
    assert doc.cards[0]["body"]["text"] == "Body"


def test_wire_refusal_carries_the_mutator_code():
    """A card dict whose content violates an invariant raises QuillmarkError
    under the code the addressed mutator mints, not a bare ValueError: routing
    is `diagnostics[0].code`. A dict whose *shape* the binding cannot read at
    all stays a ValueError."""
    doc = Document.parse(SIMPLE_MD)

    def with_field(key, value):
        return {
            "kind": "note",
            "payload_items": [{"type": "field", "key": key, "value": value}],
        }

    with raises_edit_code("edit::invalid_kind_name"):
        doc.unchecked.insert_card(make_card("BadKind", {"x": 1}))
    with raises_edit_code("edit::invalid_field_name"):
        doc.unchecked.insert_card(with_field("bad-name", 1))
    with raises_edit_code("parse::invalid_quill_reference"):
        doc.unchecked.insert_card({"kind": "note", "quill": "@nope"})


def test_a_composable_card_carries_its_id():
    """Every composable card reads an `id`, minted where none was spelled,
    kept through markdown; a placed card keeps a fresh one and refuses a
    held or malformed one."""
    doc = Document.parse(
        "~~~yaml\n$quill: q\n~~~\n\n# note ::\n\nA note.\n"
    )
    card_id = doc.cards[0]["id"]
    assert "id" not in doc.document_card
    assert f"$id: {card_id}\n" in doc.to_markdown()
    assert Document.parse(doc.to_markdown()).cards[0]["id"] == card_id

    doc.unchecked.insert_card({**make_card("note", {}), "id": "chosen"})
    assert doc.cards[1]["id"] == "chosen"
    with raises_edit_code("edit::duplicate_card_id"):
        doc.unchecked.insert_card({**make_card("note", {}), "id": card_id})
    with raises_edit_code("edit::invalid_card_id"):
        doc.unchecked.insert_card({**make_card("note", {}), "id": "-x"})


def test_unknown_card_key_is_a_loud_error():
    """An unknown card key fails at deserialize time as a ValueError rather than
    yielding a card missing it."""
    doc = Document.parse(SIMPLE_MD)
    with pytest.raises(ValueError, match="stray"):
        doc.unchecked.insert_card({"kind": "note", "stray": 1})
    assert doc.cards == []


def test_negative_index_is_out_of_range():
    """Indices count from the front, so -1 addresses no card rather than the last
    one. Every index-taking surface answers it as it answers an index past the
    end: `edit::index_out_of_range` where the verb raises, `None` where it
    answers absence."""
    doc = Document.parse(MD_WITH_CARDS)
    with raises_edit_code("edit::index_out_of_range") as exc_info:
        doc.card(-1)
    assert exc_info.value.diagnostics[0].args["index"] == -1
    with raises_edit_code("edit::index_out_of_range"):
        doc.move_card(-1, 0)
    with raises_edit_code("edit::index_out_of_range"):
        doc.unchecked.insert_card({"kind": "note"}, at=-1)
    with raises_edit_code("edit::index_out_of_range"):
        doc.store_ext({}, card=-1)
    with raises_edit_code("edit::index_out_of_range"):
        doc.card(2)
    with raises_edit_code("edit::index_out_of_range"):
        doc.hash_at(card=2)
    assert doc.remove_card(-1) is None
    assert doc.remove_card(99) is None
    assert len(doc.cards) == 2

    quill = status_report_quill()
    typed = Document("status_report@0.2.0")
    ed = quill.writer(typed)
    ed.add_card("milestone", {"title": "Door frame"})
    with raises_edit_code("edit::index_out_of_range"):
        ed.set("title", "Rehearsal", card=-1)
    with raises_edit_code("edit::index_out_of_range"):
        quill.reader(typed).get("title", card=-1)
    with raises_edit_code("edit::index_out_of_range"):
        ed.hash_at(card=1)


def test_unsupported_value_types_are_refused():
    """At the boundary, rather than as the value's repr — a tuple stored as
    "('a', 'b')" only surfaces as garbage at render or read-back."""
    doc = Document.parse(SIMPLE_MD)
    for bad in [("a", "b"), {"x"}, b"bytes", object()]:
        with pytest.raises(ValueError, match="no JSON form"):
            doc.store_ext({"k": bad})


def test_a_date_and_a_datetime_are_written_as_their_field_reads_them(tmp_path):
    """A field holds wall-clock time to the second, so an aware datetime is
    refused by name rather than stored in a spelling the field would refuse."""
    (tmp_path / "Quill.yaml").write_text(
        "quill: { name: dated, version: 1.0.0, backend: typst, description: d }\n"
        "schema:\n"
        "  document:\n"
        "    fields:\n"
        "      day: { type: date, description: d }\n"
        "      at: { type: datetime, description: d }\n"
    )
    doc = Document("dated@1.0.0")
    writer = Quill.from_path(tmp_path).writer(doc)
    at = datetime.datetime(2026, 8, 30, 0, 0, 5, 250)
    writer.set_all({"day": datetime.date(2026, 8, 30), "at": at})
    assert field(doc.document_card, "day") == "2026-08-30"
    assert field(doc.document_card, "at") == "2026-08-30T00:00:05"
    with pytest.raises(ValueError, match="tzinfo"):
        writer.set("at", at.replace(tzinfo=datetime.timezone.utc))


def test_ext_mutators_on_main_and_card():
    """store_ext / remove_ext take one `card=` selector over the whole axis;
    remove_ext answers with what it took."""
    doc = Document.parse(MD_WITH_CARDS)
    doc.store_ext({"agent": {"n": 1}})
    doc.store_ext({"agent": {"note": "y"}}, card=0)
    assert doc.cards[0]["ext"] == {"agent": {"note": "y"}}
    assert doc.remove_ext(card=0) == {"agent": {"note": "y"}}
    assert doc.cards[0]["ext"] is None
    assert doc.remove_ext() == {"agent": {"n": 1}}
    assert doc.document_card["ext"] is None
    assert doc.remove_ext() is None
    with raises_edit_code("edit::index_out_of_range"):
        doc.remove_ext(card=5)


def test_a_card_reads_takes_and_drops_a_label():
    doc = Document.parse("~~~yaml\n$quill: q\n~~~\n\n# note :: Law {#sec:law}\n")
    card = doc.cards[0]
    assert card["label"] == "sec:law"
    assert doc.document_card["label"] is None

    doc.set_card_label(card["id"], None)
    assert doc.cards[0]["label"] is None
    doc.set_card_label(0, "sec:new")
    assert "{#sec:new}" in doc.to_markdown()
    with raises_edit_code("edit::invalid_label"):
        doc.set_card_label(0, "a b")


def test_a_document_holds_one_bibliography_guarded_by_its_hash():
    doc = Document.parse(
        '~~~yaml\n$quill: q\n$bibliography: "@book{a, title={A}}"\n~~~\n'
    )
    assert doc.bibliography == "@book{a, title={A}}"
    read = doc.bibliography_hash()
    doc.set_bibliography("@book{b, title={B}}", base_hash=read)
    with raises_edit_code("edit::stale_base") as exc_info:
        doc.set_bibliography(None, base_hash=read)
    diagnostic = exc_info.value.diagnostics[0]
    assert diagnostic.path == "document.bibliography"
    assert diagnostic.args == {"current": doc.bibliography_hash()}
    assert Document.from_stored(doc.to_stored()).bibliography == "@book{b, title={B}}"
    doc.set_bibliography(None)
    assert doc.bibliography is None
