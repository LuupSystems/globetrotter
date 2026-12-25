### Globetrotter Zig example

This example calls the functions that the `zig` output generates and renders the texts with
a few lines of Zig, which replace each `{{name}}`.

With `globetrotter` and Zig 0.17 installed:

```bash
globetrotter
zig test src/texts.zig
zig run src/main.zig
```

In this repository, `task example:zig` generates and tests it with the checked-out
`globetrotter`.
