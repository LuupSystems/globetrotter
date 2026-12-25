### Globetrotter Ruby example

This example calls the functions that the `ruby` output generates and renders the texts with
[Mustache](https://github.com/mustache/mustache).

With `globetrotter` and Ruby 3.2 or newer installed:

```bash
globetrotter
bundle install
bundle exec ruby test/texts_test.rb
bundle exec ruby main.rb
```

In this repository, `task example:ruby` generates and tests it with the checked-out
`globetrotter`.
