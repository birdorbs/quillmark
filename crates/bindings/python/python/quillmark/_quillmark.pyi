"""Type stubs for the compiled `quillmark._quillmark` extension.

The package's API reference: signatures, each with what it does in a line.
`python -m pydoc quillmark` prints the longer runtime docstrings. Hand-kept in
step with `src/types.rs` / `src/enums.rs`.

A card is a plain dict and a field's value is whatever JSON maps to, so both are
`Any`-shaped: their schemas are the quill's, not Python's.
"""

from collections.abc import Sequence
from datetime import date
from pathlib import Path
from typing import Any, Literal, TypedDict, final, overload, type_check_only

__all__ = [
    "Artifact",
    "Diagnostic",
    "Document",
    "Engine",
    "Location",
    "OutputFormat",
    "Quill",
    "QuillmarkError",
    "Reader",
    "RenderResult",
    "Severity",
    "Unchecked",
    "Writer",
    "diff",
    "export_markdown",
    "import_markdown",
    "is_inline",
    "is_lines",
    "is_plain",
    "normalize",
    "repair",
]

@final
class QuillmarkError(Exception):
    """What every refusal raises. `diagnostics` is never empty, and its first entry is an error.

    A value with no JSON form, such as `nan`, and a malformed quill reference raise
    `ValueError` instead, but `set_all` lists such a value among its diagnostics.
    """

    diagnostics: list[Diagnostic]

@final
class Severity:
    """How serious a diagnostic is."""

    ERROR: Severity
    WARNING: Severity

    @property
    def name(self) -> str:
        """`"ERROR"` or `"WARNING"`."""
    @staticmethod
    def all() -> list[Severity]:
        """Every severity."""
    def __repr__(self) -> str: ...

@final
class OutputFormat:
    """A format to render to."""

    PDF: OutputFormat
    SVG: OutputFormat
    PNG: OutputFormat
    DOCX: OutputFormat

    @property
    def name(self) -> str:
        """The format's name, such as `"PDF"`."""
    @staticmethod
    def all() -> list[OutputFormat]:
        """Every format."""
    def __repr__(self) -> str: ...

@final
class Location:
    """A place in a source file: `line` counts from 1."""

    @property
    def file(self) -> str: ...
    @property
    def line(self) -> int: ...
    @property
    def column(self) -> int: ...

@final
class Diagnostic:
    """One problem. Branch on `code`; `str(d)` is the text the command line prints."""

    @property
    def severity(self) -> Severity:
        """`Severity.ERROR` or `Severity.WARNING`."""
    @property
    def message(self) -> str:
        """What is wrong, in English."""
    @property
    def code(self) -> str | None:
        """The stable identity to branch on, such as `edit::unknown_field`."""
    @property
    def location(self) -> Location | None:
        """The place in a source file, where there is one."""
    @property
    def hint(self) -> str | None:
        """What to change, where there is one to suggest."""
    @property
    def path(self) -> str | None:
        """The field, as `document.<field>` or `cards.<kind>[<i>].<field>`.

        `cards[<i>]` is a card that is not there.
        """
    @property
    def args(self) -> dict[str, Any]:
        """The facts `message` spells out, by name, for wording it yourself."""
    def __str__(self) -> str: ...
    def __repr__(self) -> str: ...

@final
class Artifact:
    """One rendered file."""

    @property
    def bytes(self) -> bytes:
        """The file's bytes, copied on each read."""
    @property
    def format(self) -> OutputFormat:
        """The format of this file."""
    @property
    def mime_type(self) -> str:
        """Its MIME type, such as `application/pdf`."""
    def save(self, path: str | Path) -> None:
        """Write the file to `path`."""

@final
class RenderResult:
    """What a render returns."""

    @property
    def artifacts(self) -> list[Artifact]:
        """One artifact for a PDF or Word file, one per page for SVG and PNG."""
    @property
    def warnings(self) -> list[Diagnostic]:
        """What `quill.validate` warns of, then what the compile did."""
    @property
    def format(self) -> OutputFormat:
        """The format rendered."""
    @property
    def regions(self) -> list[dict[str, Any]]:
        """Where each field landed, under `render(..., regions=True)`.

        Each is a dict of `field`, `page`, `rect` as `[x0, y0, x1, y1]` in PDF points
        from the bottom left, and `span`, the characters covered, or `None`.
        """

@final
class Document:
    """One document: a blank one, or one parsed or loaded. It knows no schema.

    No field is required: one left unset renders as its schema `default:`, or blank.
    Set fields through `quill.writer(doc)`. In every method `card=None` is the
    document card, a `str` the card with that `$id`, and an `int` the card at that index,
    counted from 0; a negative index names no card. `apply`, `revise` and `replace`
    take a card by `$id` alone.
    """

    def __new__(cls, quill_ref: str) -> Document:
        """Make a blank document of a quill named `"name"` or `"name@version"`."""
    @staticmethod
    def parse(markdown: str) -> Document:
        """Read Markdown without a quill. Prefer `quill.parse`, which reads each field by its type."""
    @staticmethod
    def from_stored(json: str) -> Document:
        """Load what `to_stored` returned, migrating an older version."""
    @staticmethod
    def storage_version_of(json: str) -> str | None:
        """The version tag of stored JSON, or `None` where it has none."""
    @staticmethod
    def current_storage_version() -> str:
        """The version tag `to_stored` writes."""
    @staticmethod
    def markdown_rules() -> str:
        """The rules of Quillmark Markdown as text, for a prompt."""
    @staticmethod
    def quill_ref_hint() -> str:
        """The grammar of a `$quill` reference as text."""
    @overload
    def to_markdown(self, *, annotated: Literal[False] = False) -> str:
        """Return the document as Markdown. `annotated=True` also marks comment anchors."""
    @overload
    def to_markdown(self, *, annotated: Literal[True]) -> AnnotatedMarkdown: ...
    def to_stored(self) -> str:
        """Return the document as versioned JSON, the form to store."""
    def hash(self) -> str:
        """The hash of the stored form."""
    def hash_at(self, field: str | None = None, card: int | str | None = None) -> str:
        """The hash of the body, or of a rich text field: the `base` of a write."""
    @property
    def quill_ref(self) -> str:
        """The `$quill` reference, `"name"` or `"name@version"`."""
    def set_quill_ref(self, ref_str: str) -> None:
        """Point the document at another quill."""
    @property
    def bibliography(self) -> str | None:
        """The works the document cites, as BibTeX: `$bibliography` in its Markdown. `None` where it has none."""
    def set_bibliography(self, text: str | None, *, base_hash: str | None = None) -> None:
        """Replace the bibliography, stored as given. `None` or blank text removes it.

        `base_hash` is the `bibliography_hash()` you read. One that hashes otherwise raises `edit::stale_base`.
        """
    def bibliography_hash(self) -> str:
        """The hash of the bibliography: the `base_hash` of `set_bibliography`."""
    def clone(self) -> Document:
        """A copy."""
    def equals(self, other: Document) -> bool:
        """Whether two documents hold the same, as `==` does."""
    def __copy__(self) -> Document: ...
    def __deepcopy__(self, _memo: Any) -> Document: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __repr__(self) -> str: ...
    @property
    def card_count(self) -> int:
        """How many cards follow the document card."""
    @property
    def warnings(self) -> list[Diagnostic]:
        """What the parse or load warned of."""
    @property
    def document_card(self) -> dict[str, Any]:
        """The document card, as a dict of `kind`, `quill`, `title`, `payload_items`, `ext`, `seed` and `body`.

        `title` is a content dict. As a field name, `title` reads and writes it.
        A snapshot: changing it does not change the document.
        """
    @property
    def cards(self) -> list[dict[str, Any]]:
        """The other cards, dicts of `document_card`'s shape, each with its `id`. Snapshots, as `document_card` is."""
    def card(self, index: int) -> dict[str, Any]:
        """One of `cards`, by index. One out of range raises `edit::index_out_of_range`."""
    def seed_overlay(self, kind: str) -> Any:
        """The values new cards of a kind start with in this document, or `None`."""
    def remove_field(self, name: str, card: int | str | None = None) -> Any:
        """Remove a field and return its value, or `None` where it is unset."""
    def store_ext(self, value: Any, card: int | str | None = None) -> None:
        """Replace a card's `$ext`, a dict of your own that never renders."""
    def remove_ext(self, card: int | str | None = None) -> Any:
        """Remove a card's `$ext` and return it."""
    def store_seed_overlay(self, card_kind: str, overlay: Any) -> None:
        """Set the values new cards of a kind start with in this document."""
    def remove_seed_overlay(self, card_kind: str) -> Any:
        """Remove those values and return them."""
    @property
    def unchecked(self) -> Unchecked:
        """The writes no schema checks."""
    def remove_card(self, index: int) -> dict[str, Any] | None:
        """Remove a card and return it, or `None` where there is none."""
    def set_card_label(self, card: int | str, label: str | None) -> None:
        """Set the label a reference names a card by, `{#label}` on its line. `None` removes it."""
    def move_card(self, from_idx: int, to_idx: int) -> None:
        """Move a card to another index."""
    def anchor_contexts(self) -> list[AnchorContext]:
        """Every comment anchor with the text around it, to store beside a comment."""
    def anchor_context(self, id: str) -> AnchorContext | None:
        """One anchor's, or `None`."""
    def reattach(
        self,
        selectors: Sequence[AnchorContext],
        changes: dict[str, Change] | None = None,
    ) -> Reattached:
        """Put dropped anchors back where their quote is found exactly once."""
    def read(self, field: str | None = None, card: int | str | None = None) -> Content:
        """The body, or a content field, as a content value."""
    @overload
    def to_markdown_at(
        self, field: str | None = None, card: int | str | None = None, *, annotated: Literal[False] = False
    ) -> str:
        """The body, or a content field, as Markdown."""
    @overload
    def to_markdown_at(
        self, field: str | None = None, card: int | str | None = None, *, annotated: Literal[True]
    ) -> AnnotatedExport: ...
    def apply(
        self,
        change: Change,
        field: str | None = None,
        card: str | None = None,
        base: str | None = None,
    ) -> Receipt:
        """Apply a change, all its steps or none. A `base` that is not the current hash raises `edit::stale_base`."""
    def revise(
        self,
        markdown: str,
        field: str | None = None,
        card: str | None = None,
        base: str | None = None,
    ) -> Receipt:
        """Rewrite the body or a field from Markdown, keeping the anchors on text that stays."""
    def replace(
        self,
        content: Content,
        field: str | None = None,
        card: str | None = None,
        base: str | None = None,
    ) -> Receipt:
        """Replace the body or a field with a content value."""

# A content value: `text` (a `\n` opens a block, U+2028 is a hard break, U+FFFC
# an island's character), `blocks`, and the optional `containers`, `marks`,
# `anchors`, `islands` and `codec`, which a `text` field's value spells
# `"plain"`. Offsets count code points.
Content = dict[str, Any]

# An edit: `{"steps": [...]}`, each step a dict of one key naming it.
Change = dict[str, Any]

@type_check_only
class MovedAnchor(TypedDict):
    id: str
    before: str
    after: str
    # What moved, the first that holds: "position" (an anchor step put it
    # other than where the write's text edits carry it), "block" (its start
    # sits in another block), "context" (its text or the eight characters
    # either side read otherwise).
    reason: Literal["position", "block", "context"]

@type_check_only
class ReceiptDroppedAnchor(AnchorContext, total=False):
    island: str
    slot: str

@type_check_only
class Receipt(TypedDict):
    """What a content write changed. `hash` is the next write's `base`."""

    applied: Change
    # Takes the value back to the one the write read, applied with
    # `base=hash`; its own receipt's `inverse` redoes the write. A field the
    # write first set is left holding empty content, not removed, and one of
    # more than 16384 steps is refused with `edit::too_many_steps`.
    inverse: Change
    hash: str
    dropped_anchors: list[ReceiptDroppedAnchor]
    moved_anchors: list[MovedAnchor]
    warnings: list[Diagnostic]
    # Each placeholder id the change gave a record it put, and the id the
    # write minted for it.
    minted: dict[str, str]

def diff(before: Content, after: Content) -> Change:
    """Return the change that takes one content value to another."""

@type_check_only
class Imported(TypedDict):
    content: Content
    warnings: list[Diagnostic]

@type_check_only
class AnchorLine(TypedDict):
    id: str
    # The text of the line the anchor's start sits on, island slots removed,
    # or of the cell or note holding it.
    line: str

@type_check_only
class AnnotatedExport(TypedDict):
    markdown: str
    anchors: list[AnchorLine]

@type_check_only
class DocumentAnchorLine(AnchorLine):
    path: str
    card_id: str | None

@type_check_only
class AnnotatedMarkdown(TypedDict):
    markdown: str
    anchors: list[DocumentAnchorLine]

def import_markdown(
    markdown: str, *, shape: Literal["line", "lines", "blocks"] | None = None
) -> Imported:
    """Return Markdown as a content value, with warnings. `shape` is as a field declares it."""
@overload
def export_markdown(content: Content, *, annotated: Literal[False] = False) -> str:
    """Return a content value as Markdown. `annotated=True` also marks comment anchors."""
@overload
def export_markdown(content: Content, *, annotated: Literal[True]) -> AnnotatedExport: ...
def normalize(content: Content) -> Content:
    """Return the content in its one canonical spelling."""
def is_inline(content: Content) -> bool:
    """Whether the content is a single paragraph."""
def is_lines(content: Content) -> bool:
    """Whether the content is paragraphs alone."""
def is_plain(content: Content) -> bool:
    """Whether the content is paragraphs with no formatting."""

@type_check_only
class Repaired(TypedDict):
    content: Content
    repairs: list[dict[str, Any]]
    # The change from the merged text to the content's: a position mapped
    # through it lands where repair puts an anchor there.
    change: Change

def repair(raw: dict[str, Any]) -> Repaired:
    """Mend a value merged from several editors."""
@type_check_only
class AnchorContext(TypedDict):
    """Where a comment anchor sits: the text it marks, and up to 32 characters either side."""

    id: str
    path: str
    card_id: str | None
    quote: str
    prefix: str
    suffix: str

@type_check_only
class Reattached(TypedDict):
    reattached: list[AnchorContext]
    orphaned: list[AnchorContext]

@type_check_only
class CardAdded(TypedDict):
    """The new card's `$id`, and what its Markdown could not hold."""

    id: str
    warnings: list[Diagnostic]

@type_check_only
class FieldsSet(TypedDict):
    """The comment anchors a write dropped, and the Markdown a field could not hold."""

    dropped_anchors: list[AnchorContext]
    warnings: list[Diagnostic]

DocumentRevised = TypedDict(
    "DocumentRevised",
    {
        "dropped_anchors": list[AnchorContext],
        "warnings": list[Diagnostic],
        "from": list[int | None],
    },
)

@final
class Quill:
    """A loaded quill. Load it once and share it."""

    @staticmethod
    def from_path(path: str | Path) -> Quill:
        """Load a quill directory or a `.quill` file."""
    @staticmethod
    def from_bundle(bytes: bytes) -> Quill:
        """Load the bytes of a `.quill` file."""
    def to_bundle(self) -> bytes:
        """Return the quill as `.quill` bytes."""
    @property
    def backend_id(self) -> str:
        """`"typst"` or `"acroform"`."""
    @property
    def warnings(self) -> list[Diagnostic]:
        """What the load found short of refusing the quill."""
    @property
    def quill_ref(self) -> str:
        """`"name@version"`."""
    @property
    def metadata(self) -> dict[str, Any]:
        """The `quill:` section of `Quill.yaml`."""
    @property
    def schema(self) -> Any:
        """The fields and cards the quill declares."""
    @property
    def authoring_schema(self) -> dict[str, Any]:
        """The JSON Schema of a document written as JSON, for a language model."""
    def to_authoring(self, doc: Document) -> dict[str, Any]:
        """Return a document as the JSON `from_authoring` reads."""
    def from_authoring(self, value: dict[str, Any]) -> Document:
        """Make a document from a dict of `title`, `fields`, `body`, `bibliography` and `cards`."""
    def writer(self, doc: Document) -> Writer:
        """Bind a writer to `doc`."""
    def reader(self, doc: Document) -> Reader:
        """Bind a reader to `doc`."""
    def references(self, doc: Document) -> list[str]:
        """The image keys the document names, for `render`'s `attachments`."""
    def validate(self, doc: Document) -> list[dict[str, Any]]:
        """Check a document and return a list of diagnostic dicts. An error among them blocks a render."""
    def parse(self, markdown: str) -> Document:
        """Make a document from Markdown, reading each field by the quill's schema."""
    def conform(self, doc: Document) -> list[dict[str, Any]]:
        """Bring a document from `Document.parse` or `from_stored` to the quill's types, in place.

        Returns diagnostic dicts for the values that do not fit.
        """
    def empty_document(self) -> Document:
        """A blank document of this quill."""
    def example_document(self) -> Document | None:
        """The document with every declared `example` filled in, or `None` where there is none."""
    def seed_document(self) -> Document:
        """A starter to fill in: one card of each kind, holding its `seed`."""
    def seed_document_card(self) -> dict[str, Any]:
        """The starter's document card, as a dict."""
    def seed_card(
        self, card_kind: str, overlay: Any | None = None
    ) -> dict[str, Any] | None:
        """One starter card, or `None` for a kind not declared. `overlay` takes `doc.seed_overlay(kind)`."""

@final
class Unchecked:
    """Writes no schema checks, for storage and migration tools that hold no quill."""

    def store_field(self, name: str, value: Any, card: int | str | None = None) -> None:
        """Store a field as given."""
    def insert_card(
        self, card: Any, at: int | None = None
    ) -> str:
        """Insert a card dict, at the end or at `at`, and return its `$id`."""

@final
class Writer:
    """Writes a document's fields by their declared types, from `quill.writer(doc)`.

    Make one, write, and drop it. `card` names a card as on `Document`.
    """

    @property
    def document(self) -> Document:
        """The document it writes to."""
    def hash(self) -> str:
        """The document's hash, the `base_hash` of `revise_document`."""
    def hash_at(self, field: str | None = None, card: int | str | None = None) -> str:
        """The hash of the body or a field, the `base_hash` of `revise`."""
    def set(self, name: str, value: Any, card: int | str | None = None) -> FieldsSet:
        """Write one field, converting the value to its declared type.

        A value that does not fit and a name the quill does not declare each raise.
        `None` clears the field.
        """
    def set_all(self, fields: dict[str, Any], card: int | str | None = None) -> FieldsSet:
        """Write several fields, all or none. The error has a diagnostic for each bad one."""
    def revise(
        self,
        text: str,
        field: str | None = None,
        card: int | str | None = None,
        *,
        base_hash: str | None = None,
    ) -> Receipt:
        """Rewrite the body from Markdown, or a `richtext` or `text` field from its text.

        Comment anchors stay on text that stays. A `base_hash` that is not the current
        hash raises `edit::stale_base`.
        """
    def revise_document(
        self,
        markdown: str,
        *,
        base_hash: str | None = None,
    ) -> DocumentRevised:
        """Replace the whole document from Markdown, keeping the anchors on text that stays."""
    def add_card(
        self,
        kind: str,
        fields: dict[str, Any] | None = None,
        body: str | None = None,
        at: int | None = None,
    ) -> CardAdded:
        """Add a card at the end, or at index `at`, with an optional Markdown body.

        The `id` it returns names the card for good: pass it as `card`.
        """
    def remove_card(self, index: int) -> dict[str, Any] | None:
        """Remove a card and return it, or `None` where there is none."""

@final
class Reader:
    """Reads a document's fields by their declared types, from `quill.reader(doc)`.

    A read never converts a value. `card` names a card as on `Document`.
    """

    @property
    def document(self) -> Document:
        """The document it reads."""
    def get(self, field: str | None = None, card: int | str | None = None) -> Any:
        """The body or a rich text field as Markdown, any other field as stored.

        `None` where it is unset. A name the quill does not declare raises.
        """
    def get_content(
        self, field: str | None = None, card: int | str | None = None
    ) -> dict[str, Any] | None:
        """The body or a text field as a content value."""
    def get_content_at(
        self, name: str, path: Sequence[str | int], card: int | str | None = None
    ) -> dict[str, Any] | None:
        """The same inside an array or object field, at a path such as `["items", 0]`."""

@type_check_only
class FontFace(TypedDict):
    """A font face a writer can pick, and its file's bytes."""

    family: str
    weight: int
    style: Literal["normal", "italic", "oblique"]
    index: int
    data: bytes

@final
class Engine:
    """The renderer. One serves a whole process, from any thread."""

    def __new__(cls, fonts: list[bytes] | None = None) -> Engine:
        """`fonts` are font files a writer can pick from in the text."""
    def render(
        self,
        quill: Quill,
        doc: Document,
        format: OutputFormat | None = None,
        ppi: float | None = None,
        pages: list[int] | None = None,
        regions: bool = False,
        today: date | None = None,
        title: str | None = None,
        attachments: dict[str, bytes] | None = None,
    ) -> RenderResult:
        """Render a document. The default format is the backend's first.

        `ppi` sets the resolution of a PNG, 144 by default, and no side of a page may
        pass 16384 pixels. `pages` picks pages of a PNG or SVG render, counted from 0;
        PDF and Word refuse it. `today` is the date a `today` field prints, the local
        date by default. `title` is the title in a PDF or Word file. `attachments` maps
        each image key to its bytes. The GIL is released during the render.
        """
    def supported_formats(self, quill: Quill) -> list[OutputFormat]:
        """The formats the quill can render to."""
    def registered_backends(self) -> list[str]:
        """The backends in this build, in no fixed order."""
    def font_faces(self, quill: Quill) -> list[FontFace]:
        """The font faces a writer can pick from."""
