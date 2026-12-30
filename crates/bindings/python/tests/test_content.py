"""The content model across the Python boundary: the write primitive `apply`,
its producers `revise` and `replace`, the reads, and the pure helpers over
changes. Offsets count code points."""

import pytest
from quillmark import Document, diff, export_markdown, import_markdown, is_inline, is_lines, is_plain, normalize, repair

from conftest import raises_edit_code

MD = "~~~yaml\n$quill: test_quill\n~~~\n\nhello world\n"


def test_a_receipt_carries_the_normalized_change_and_the_inverse_that_undoes_it():
    doc = Document.parse(MD)
    before = doc.read()
    base = doc.hash_at()
    receipt = doc.apply({"steps": [{"splice": {"at": 0, "delete": "hello", "insert": "hi"}}]}, base=base)
    assert doc.read()["text"] == "hi world"
    assert receipt["hash"] == doc.hash_at()
    assert receipt["dropped_anchors"] == [] and receipt["warnings"] == []
    with raises_edit_code("edit::stale_base") as err:
        doc.apply({"steps": [{"splice": {"at": 0, "insert": "XX "}}]}, base=base)
    assert doc.hash_at() == receipt["hash"]
    assert err.value.diagnostics[0].args == {"current": receipt["hash"]}
    after = doc.read()
    undone = doc.apply(receipt["inverse"], base=receipt["hash"])
    assert doc.read() == before
    doc.apply(undone["inverse"], base=undone["hash"])
    assert doc.read() == after


def test_a_refused_change_writes_nothing():
    doc = Document.parse(MD)
    before = doc.read()
    change = {"steps": [{"mark": {"start": 0, "end": 5, "type": "strong", "add": True}}, {"splice": {"at": 99, "insert": "x"}}]}
    with raises_edit_code("edit::content_apply") as err:
        doc.apply(change)
    assert err.value.diagnostics[0].path == "document.body"
    assert doc.read() == before
    with pytest.raises(ValueError):
        doc.apply({"steps": "nope"})
    with pytest.raises(ValueError, match="delet"):
        doc.apply({"steps": [{"splice": {"at": 0, "delet": "hello", "insert": "hi"}}]})
    with pytest.raises(ValueError, match="qoute"):
        doc.apply({"steps": [{"mark": {"start": 0, "end": 5, "type": "strong", "add": True, "qoute": "hello"}}]})


def test_offsets_count_code_points():
    doc = Document.parse("~~~yaml\n$quill: test_quill\n~~~\n\n😀 **bold**\n")
    assert doc.read()["marks"] == [{"start": 2, "end": 6, "type": "strong"}]
    doc.apply({"steps": [{"splice": {"at": 1, "delete": "", "insert": "!"}}]})
    assert doc.read()["text"] == "😀! bold"


def test_revise_and_replace_name_the_anchors_they_drop():
    doc = Document.parse("~~~yaml\n$quill: test_quill\n~~~\n\nThe committee met on Monday to plan.\n")
    doc.apply({"steps": [{"anchor": {"id": "m1", "start": 14, "end": 27}}]})
    assert doc.to_markdown_at(annotated=True)["markdown"] == 'The committee <qm-anchor ref="m1"></qm-anchor>met on Monday to plan.'
    receipt = doc.revise("The board met on Monday to plan.")
    assert receipt["dropped_anchors"] == []
    assert doc.read()["anchors"] == [{"id": "m1", "start": 10, "end": 23}]

    other = doc.clone()
    receipt = other.replace({"text": "Nothing.", "blocks": [{"id": "b0", "kind": "para"}]})
    assert receipt["dropped_anchors"] == [
        {"id": "m1", "path": "document.body", "card_id": None, "quote": "met on Monday", "prefix": "The board ", "suffix": " to plan."}
    ]
    assert "anchors" not in other.read()


def test_diff_answers_without_a_document():
    doc = Document.parse(MD)
    before = doc.read()
    doc2 = Document.parse("~~~yaml\n$quill: test_quill\n~~~\n\nhello brave world\n")
    doc.apply(diff(before, doc2.read()))
    assert doc.read()["text"] == "hello brave world"


def test_repair_answers_the_change_from_the_merged_text():
    merged = {"text": "a\rb", "blocks": [{"id": "b0", "kind": "para"}], "anchors": [{"id": "p", "start": 2, "end": 2}]}
    read = repair(merged)
    assert read["content"]["text"] == "ab"
    assert read["change"] == {"steps": [{"splice": {"at": 1, "delete": "\r", "insert": ""}}]}
    assert read["content"]["anchors"] == [{"id": "p", "start": 1, "end": 1}]
    valid = {"text": "ab", "blocks": [{"id": "b0", "kind": "para"}]}
    assert repair(valid) == {"content": valid, "repairs": [], "change": {"steps": []}}


def test_the_markdown_import_and_export_and_the_predicates_hold_no_document():
    imported = import_markdown("Hello *world*.\n\n- one")
    content = imported["content"]
    assert imported["warnings"] == []
    assert export_markdown(content) == "Hello *world*.\n\n- one"
    assert not is_inline(content) and not is_plain(content)
    assert is_inline(import_markdown("Hello.")["content"])
    lines = import_markdown("1. 123 OG/CC\n- *123* MXG/CC", shape="lines")["content"]
    assert is_lines(lines) and not is_lines(content)
    assert export_markdown(import_markdown("A long\nsubject", shape="line")["content"]) == "A long subject"
    assert normalize(content) == content
    doc = Document.parse(MD)
    doc.apply({"steps": [{"anchor": {"id": "a", "start": 0, "end": 5}}]})
    read = export_markdown(doc.read(), annotated=True)
    assert read == {"markdown": '<qm-anchor ref="a"></qm-anchor>hello world', "anchors": [{"id": "a", "line": "hello world"}]}
    assert doc.to_markdown(annotated=True)["anchors"] == [{"id": "a", "path": "document.body", "card_id": None, "line": "hello world"}]
