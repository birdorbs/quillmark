"""Tests for rendering workflow."""

import base64
import datetime

import pytest

from quillmark import OutputFormat, Document, Quill

from conftest import status_report_quill


def test_pdf_artifact_reads_share_one_buffer(engine, status_report_md, tmp_path):
    """Re-reading `artifacts` hands back the same objects, and `bytes` is what `save` wrote."""
    quill = status_report_quill()
    result = engine.render(quill, Document.parse(status_report_md), OutputFormat.PDF)

    artifact = result.artifacts[0]
    assert result.artifacts[0] is artifact
    assert result.format == OutputFormat.PDF
    assert artifact.format == OutputFormat.PDF
    assert artifact.mime_type == "application/pdf"

    output_path = tmp_path / "output.pdf"
    artifact.save(output_path)
    assert artifact.bytes
    assert output_path.read_bytes() == artifact.bytes


def test_engine_render_regions_sidecar(engine, status_report_md):
    """Each region is a dict whose `field` is a `DocPath`, translated from the
    backend's plate space at the boundary, and whose `span` is `None` for a
    scalar or widget."""
    quill = status_report_quill()
    parsed = Document.parse(status_report_md)

    result = engine.render(quill, parsed, OutputFormat.PDF, regions=True)

    regions = result.regions
    assert regions
    for r in regions:
        assert isinstance(r["field"], str) and not r["field"].startswith("$")
        assert isinstance(r["page"], int)
        assert isinstance(r["rect"], list) and len(r["rect"]) == 4
        assert r["span"] is None or (isinstance(r["span"], list) and len(r["span"]) == 2)
    body_segments = [r for r in regions if r["field"] == "document.body"]
    assert any(r["span"] is not None for r in body_segments)


def test_render_dates_a_today_field(engine, tmp_path):
    """`today` is the render date: a given `datetime.date`, else the local one, and the plate's `datetime.today()` agrees."""

    def dated_quill(name, check):
        root = tmp_path / name
        root.mkdir()
        (root / "Quill.yaml").write_text(
            "quill:\n  name: dated\n  version: 0.1.0\n  backend: typst\n"
            "  description: A field dated by the day it renders\n"
            "typst:\n  plate_file: plate.typ\n"
            "schema:\n  document:\n    fields:\n      issued: { type: date, default: today }\n"
        )
        (root / "plate.typ").write_text(
            '#import "@local/quillmark-helper:0.2.0" as qm\n'
            "#assert.eq(qm.data.issued, datetime.today())\n"
            f"#assert({check})\n"
        )
        return Quill.from_path(str(root))

    doc = Document.parse("~~~yaml\n$quill: dated\n~~~\n")

    pinned = dated_quill("pinned", "qm.data.issued == datetime(year: 2026, month: 3, day: 14)")
    engine.render(pinned, doc, OutputFormat.SVG, today=datetime.date(2026, 3, 14))
    with pytest.raises(TypeError):
        engine.render(pinned, doc, OutputFormat.SVG, today="2026-03-14")

    local = dated_quill("local", "qm.data.issued != none")
    engine.render(local, doc, OutputFormat.SVG)


def test_render_releases_the_gil(engine, status_report_md):
    """Another Python thread runs, and edits the document, while a render compiles."""
    import threading
    import time

    quill = status_report_quill()
    body = "".join(f"\n\nLorem ipsum dolor sit amet {i}." for i in range(4000))
    doc = Document.parse(status_report_md + body)
    quill_ref = doc.quill_ref
    ticks = []
    stop = threading.Event()

    def tick():
        while not stop.is_set():
            doc.set_quill_ref(quill_ref)
            ticks.append(time.perf_counter())
            time.sleep(0.001)

    ticker = threading.Thread(target=tick)
    ticker.start()
    try:
        start = time.perf_counter()
        engine.render(quill, doc, OutputFormat.PDF)
        end = time.perf_counter()
    finally:
        stop.set()
        ticker.join()

    assert end - start > 0.05
    assert sum(start < t < end for t in ticks) >= 3


PNG = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAADklEQVR4nGM4AQYMEAoAQa4JYQOnncMAAAAASUVORK5CYII="
)


def test_a_render_draws_the_attachments_a_document_references(engine, tmp_path):
    (tmp_path / "Quill.yaml").write_text(
        "quill:\n  name: images\n  version: 1.0.0\n  backend: typst\n  description: images\n"
        "typst:\n  plate_file: plate.typ\n"
        "schema:\n  document:\n    body:\n    fields:\n      logo:\n        type: image\n"
    )
    (tmp_path / "plate.typ").write_text(
        '#import "@local/quillmark-helper:0.2.0" as qm\n'
        '#qm.image(qm.data, "logo", width: 1cm)\n#qm.data.at("$body")\n'
    )
    quill = Quill.from_path(str(tmp_path))
    doc = Document.parse(
        "~~~yaml\n$quill: images@1.0.0\nlogo:\n  src: logo.png\n  alt: The logo\n~~~\n\n![A dot](dot.png)\n"
    )
    assert quill.references(doc) == ["logo.png", "dot.png"]

    missing = engine.render(quill, doc, OutputFormat.SVG, attachments={"logo.png": PNG})
    assert [(d.code, d.path) for d in missing.warnings] == [("image::missing", "document.body")]

    drawn = engine.render(
        quill, doc, OutputFormat.SVG, attachments={"logo.png": PNG, "dot.png": PNG}
    )
    assert drawn.warnings == []
