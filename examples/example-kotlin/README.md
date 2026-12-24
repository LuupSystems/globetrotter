### Globetrotter Kotlin example

This example calls the functions that the `kotlin` output generates and renders the texts with
[Handlebars.java](https://github.com/jknack/handlebars.java).

With `globetrotter`, Java 17 or newer and [Gradle](https://gradle.org/) installed:

```bash
globetrotter
gradle test
gradle -q run
```

In this repository, `task example:kotlin` generates and tests it with the checked-out
`globetrotter`.
