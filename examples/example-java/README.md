### Globetrotter Java example

This example calls the methods that the `java` output generates and renders the texts with
[Handlebars.java](https://github.com/jknack/handlebars.java).

With `globetrotter`, Java 17 or newer and [Maven](https://maven.apache.org/) installed:

```bash
globetrotter
mvn test
mvn -q exec:java
```

In this repository, `task example:java` generates and tests it with the checked-out
`globetrotter`.
