"""Prints messages from a generated catalog."""

from generated import translations
from i18n import Translator

t = Translator("en")
print(t(translations.inbox_title()))
print(t(translations.inbox_greeting(name="Ada", count=3)))
