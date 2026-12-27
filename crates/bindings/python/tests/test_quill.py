"""Tests for the engine and quill surface: loading a quill, what it exposes
engine-free, and what the engine answers about it."""
import pytest
from quillmark import Quill, OutputFormat, QuillmarkError

from conftest import status_report_quill


def test_quill_properties(engine):
    """Quill.from_path loads engine-free, validated config data; capability
    lives on the engine, not the quill."""
    quill = status_report_quill()

    metadata = quill.metadata
    assert metadata["name"] == "status_report"
    # The key order both bindings share.
    assert list(metadata) == ["name", "version", "backend", "author", "description"]
    assert quill.backend_id == "typst"

    assert "fields" in quill.schema["document"]
    assert quill.schema["milestone"]["label"] == "Milestone"
    assert "title" not in quill.schema["milestone"]
    assert OutputFormat.PDF in engine.supported_formats(quill)


def test_a_document_crosses_the_authoring_form():
    quill = status_report_quill()
    schema = quill.authoring_schema
    assert schema["properties"]["fields"]["properties"]["lead"]["default"] == ""
    assert schema["$defs"]["milestone"]["properties"]["kind"] == {"const": "milestone"}

    authored = {
        "fields": {"project": "Hello", "lead": None},
        "body": "Some *prose*.",
        "cards": [{"kind": "milestone", "fields": {"title": "Door frame"}, "body": "Pending."}],
    }
    doc = quill.from_authoring(authored)
    assert doc.quill_ref == "status_report@0.2"
    del authored["fields"]["lead"]
    assert quill.to_authoring(doc) == authored

    with pytest.raises(QuillmarkError) as caught:
        quill.from_authoring({"fields": [], "cards": [{}]})
    assert [(d.code, d.path, d.args.get("pointer")) for d in caught.value.diagnostics] == [
        ("authoring::invalid_shape", None, "/fields"),
        ("authoring::invalid_shape", None, "/cards/0/kind"),
    ]


def test_a_quill_round_trips_through_its_bundle_and_path(tmp_path):
    quill = status_report_quill()
    bundle = quill.to_bundle()
    assert Quill.from_bundle(bundle).to_bundle() == bundle

    path = tmp_path / "status_report.quill"
    path.write_bytes(bundle)
    assert Quill.from_path(str(path)).metadata == quill.metadata

    with pytest.raises(QuillmarkError) as caught:
        Quill.from_bundle(b"not a zip")
    assert caught.value.diagnostics[0].code == "quill::bundle_invalid"


def test_warnings_carry_the_loads_advisories(tmp_path):
    """A config warning reaches the host off the loaded quill."""
    assert status_report_quill().warnings == []

    quill_dir = tmp_path / "warn_quill"
    quill_dir.mkdir()
    (quill_dir / "Quill.yaml").write_text(
        'quill:\n  name: "warn"\n  version: "1.0.0"\n  backend: "typst"\n  description: "W"\n'
        "schema:\n  document:\n    fields:\n      title: { type: text }\n"
        "  skills:\n"
        "    fields:\n      items: { type: array, items: { type: text } }\n"
    )

    quill = Quill.from_path(str(quill_dir))
    assert [d.code for d in quill.warnings] == ["quill::bodiless_card_kind"]
