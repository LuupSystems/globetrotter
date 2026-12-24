"""Prints a message from a generated catalog."""

from generated import translations
from i18n import load, render

print(render(load("en"), translations.inbox_greeting(name="Ada", count=3)))
