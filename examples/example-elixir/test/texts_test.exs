defmodule Example.TextsTest do
  use ExUnit.Case, async: true

  alias Example.{Texts, Translations}

  for {language, title, greeting} <- [
        {"en", "Inbox", "Hello Zoë & Co, you have 3 new messages."},
        {"de", "Posteingang", "Hallo Zoë & Co, du hast 3 neue Nachrichten."},
        {"fr", "Boîte de réception", "Bonjour Zoë & Co, vous avez 3 nouveaux messages."}
      ] do
    test "renders #{language}" do
      texts = Texts.load(unquote(language))
      greeting = Translations.inbox_greeting(%{count: 3, name: "Zoë & Co"})
      assert Texts.render(texts, Translations.inbox_title()) == unquote(title)
      assert Texts.render(texts, greeting) == unquote(greeting)
    end
  end

  test "rejects other arguments" do
    for arguments <- [%{count: 3}, %{count: "3", name: "Ada"}, %{count: 3, name: 42}] do
      assert_raise FunctionClauseError, fn ->
        apply(Translations, :inbox_greeting, [arguments])
      end
    end
  end
end
