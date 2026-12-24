"""Renders generated messages with the generated texts."""

import json
from pathlib import Path

import pystache

from generated.translations import Message


class Translator:
    """The texts of one language."""

    def __init__(self, language: str) -> None:
        file = Path(__file__).parent / "generated" / f"translations_{language}.json"
        self.texts = json.loads(file.read_text(encoding="utf-8"))["translations"]
        # The texts are not HTML, and a missing value must not leave a gap.
        self.renderer = pystache.Renderer(escape=str, missing_tags="strict")

    def __call__(self, message: Message) -> str:
        text = self.texts[message.key]
        if "literal" in text:
            return str(text["literal"])
        return str(self.renderer.render(text["template"], message.arguments))
