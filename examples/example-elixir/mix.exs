defmodule Example.MixProject do
  use Mix.Project

  def project do
    [app: :example, version: "0.0.0", elixir: "~> 1.18", deps: [{:solid, "~> 1.2"}]]
  end
end
