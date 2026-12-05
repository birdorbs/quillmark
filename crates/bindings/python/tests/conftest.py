from contextlib import contextmanager
from pathlib import Path
import pytest

from quillmark import Engine, Quill, QuillmarkError

WORKSPACE_ROOT = Path(__file__).resolve().parents[4]
RESOURCES_PATH = WORKSPACE_ROOT / "crates" / "fixtures" / "resources"
QUILLS_PATH = RESOURCES_PATH / "quills"


def field(card, key):
    """Return the value of a named field from a card's payload_items list."""
    for item in card["payload_items"]:
        if item["type"] == "field" and item["key"] == key:
            return item["value"]
    return None


def has_field(card, key):
    """True when a named field exists in a card's payload_items."""
    return any(
        i["type"] == "field" and i["key"] == key for i in card["payload_items"]
    )


def field_keys(card):
    """Iterable of all field keys in a card, in source order."""
    return [i["key"] for i in card["payload_items"] if i["type"] == "field"]


@contextmanager
def raises_edit_code(code):
    """Assert the block raises `QuillmarkError` whose primary diagnostic carries
    the given namespaced `edit::` code. Mutator identity rides on `code`, not on
    message text, so tests route on it."""
    with pytest.raises(QuillmarkError) as exc_info:
        yield exc_info
    assert exc_info.value.diagnostics[0].code == code


def make_card(kind, fields=None, body=""):
    """A card dict from a kind, a flat field mapping and a body — the shape a
    host writes for `insert_card`. `payload_items` is the wire's own form: one
    `{"type": "field", "key", "value"}` per field, in insertion order."""
    return {
        "kind": kind,
        "payload_items": [
            {"type": "field", "key": k, "value": v} for k, v in (fields or {}).items()
        ],
        "body": body,
    }


def _latest_version(quill_dir: Path) -> Path:
    """Return the latest versioned subdirectory of a quill, or the dir itself."""
    if (quill_dir / "Quill.yaml").exists():
        return quill_dir
    versions = sorted(
        (p.name for p in quill_dir.iterdir() if p.is_dir()),
        key=lambda v: [int(x) for x in v.split(".") if x.isdigit()],
    )
    if versions:
        return quill_dir / versions[-1]
    return quill_dir


def west_egg_quill():
    """The west_egg fixture quill (main text fields; an `overheard` card kind)."""
    return Quill.from_path(str(_latest_version(QUILLS_PATH / "west_egg")))


def richtext_quill():
    """The chauffeur_application fixture quill, reached for its richtext fields (headline:
    one-paragraph richtext, bio: multiline richtext)."""
    return Quill.from_path(str(_latest_version(QUILLS_PATH / "chauffeur_application")))


@pytest.fixture
def west_egg_quill_dir():
    """Return the path to the west_egg fixture quill (latest version).

    Tests must not mutate it in place.
    """
    fixture_path = _latest_version(QUILLS_PATH / "west_egg")

    assert fixture_path.exists(), f"Preferred fixture not found: {fixture_path}"

    return fixture_path


@pytest.fixture
def engine():
    return Engine()


WEST_EGG_MARKDOWN = '''~~~card-yaml
$quill: west_egg@0.1
$kind: main
author: Nick Carraway
drink: Champagne
title: "My Younger and More Vulnerable Years"
~~~

In my younger and more vulnerable years my father gave me some advice that I've been turning over in my mind ever since.

~~~card-yaml
$kind: overheard
author: Owl Eyes
~~~
Absolutely real—have pages and everything.
'''


@pytest.fixture
def west_egg_md():
    """Return a sample west_egg markdown document.

    The test owns its input: it does not depend on a bundled fixture file.
    """
    return WEST_EGG_MARKDOWN
