defmodule Example.Texts do
  @moduledoc "The generated texts of one language."

  @doc "Reads the generated texts of a language."
  def load(language) do
    file = Path.join([:code.priv_dir(:example), "translations", "#{language}.json"])
    file |> File.read!() |> JSON.decode!() |> Map.fetch!("translations")
  end

  @doc "Returns the text of a message."
  def render(texts, {key, arguments}) do
    case Map.fetch!(texts, key) do
      %{"literal" => text} ->
        text

      %{"template" => template} ->
        template
        |> Solid.parse!()
        |> Solid.render!(arguments, strict_variables: true)
        |> IO.iodata_to_binary()
    end
  end
end
