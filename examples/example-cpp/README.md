### Globetrotter C++ example

This example calls the functions that the `cpp` output generates and renders the texts with
[inja](https://github.com/pantor/inja).

With `globetrotter`, CMake 3.24 or newer and a C++17 compiler installed:

```bash
globetrotter
cmake -S . -B build
cmake --build build
ctest --test-dir build
./build/example
```

In this repository, `task example:cpp` generates and tests it with the checked-out
`globetrotter`.
