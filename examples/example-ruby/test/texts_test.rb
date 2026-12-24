# frozen_string_literal: true

require "minitest/autorun"
require_relative "../lib/texts"

class TextsTest < Minitest::Test
  EXPECTED = {
    "en" => ["Inbox", "Hello Zoë & Co, you have 3 new messages."],
    "de" => ["Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten."],
    "fr" => ["Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages."]
  }.freeze

  def test_renders_every_language
    messages = [Translations.inbox_title, Translations.inbox_greeting(count: 3, name: "Zoë & Co")]
    EXPECTED.each do |language, expected|
      texts = Texts.new(language)
      assert_equal expected, messages.map { |message| texts.render(message) }
    end
  end

  def test_rejects_missing_and_unknown_arguments
    assert_raises(ArgumentError) { Translations.inbox_greeting(count: 3) }
    assert_raises(ArgumentError) { Translations.inbox_greeting(count: 3, name: "Ada", age: 36) }
  end
end
