"""Renders every language, and holds calls that must stay type errors."""

import unittest

from generated import translations
from i18n import load, render

EXPECTED = {
    "en": ["Inbox", "Hello Zoë & Co, you have 3 new messages."],
    "de": ["Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten."],
    "fr": ["Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages."],
}


class Translations(unittest.TestCase):
    def test_every_language(self) -> None:
        for language, expected in EXPECTED.items():
            with self.subTest(language):
                messages = [
                    translations.inbox_title(),
                    translations.inbox_greeting(name="Zoë & Co", count=3),
                ]
                texts = load(language)
                self.assertEqual([render(texts, message) for message in messages], expected)


def rejected() -> None:
    """Never called: mypy fails if one of these calls is no longer an error."""
    translations.inbox_subtitle()  # type: ignore[attr-defined]
    translations.inbox_greeting(name="Ada")  # type: ignore[call-arg]
    translations.inbox_greeting(count=3)  # type: ignore[call-arg]
    translations.inbox_greeting(name=42, count=3)  # type: ignore[arg-type]
    translations.inbox_greeting(name="Ada", count="3")  # type: ignore[arg-type]
    translations.inbox_greeting(3, "Ada")  # type: ignore[call-arg]


if __name__ == "__main__":
    unittest.main()
