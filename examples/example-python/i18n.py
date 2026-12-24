"""Renders generated messages with the generated texts."""

import json
from pathlib import Path

import jinja2

from generated.translations import Message

Texts = dict[str, dict[str, str]]

# A missing value must not leave a gap in a text.
environment = jinja2.Environment(undefined=jinja2.StrictUndefined)


def load(language: str) -> Texts:
    """Reads the generated texts of a language."""
    file = Path(__file__).parent / "generated" / f"translations_{language}.json"
    texts: Texts = json.loads(file.read_text(encoding="utf-8"))["translations"]
    return texts


def render(texts: Texts, message: Message) -> str:
    """Returns the text of a message."""
    text = texts[message.key]
    if "literal" in text:
        return text["literal"]
    return environment.from_string(text["template"]).render(message.arguments)
