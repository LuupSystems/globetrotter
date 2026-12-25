# frozen_string_literal: true

require_relative "lib/texts"

puts Texts.new("en").render(Translations.inbox_greeting(count: 3, name: "Ada"))
