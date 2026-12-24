# frozen_string_literal: true

require "json"
require "mustache"
require_relative "generated/translations"

# The generated texts of one language.
class Texts
  # The texts are not HTML, so values are inserted as they are.
  class Template < Mustache
    def escape(value) = value.to_s
  end

  def initialize(language)
    file = File.join(__dir__, "generated", "#{language}.json")
    @texts = JSON.parse(File.read(file, encoding: "UTF-8")).fetch("translations")
  end

  # Returns the text of a message.
  def render(message)
    text = @texts.fetch(message.key)
    text["literal"] || Template.render(text["template"], message.arguments)
  end
end
