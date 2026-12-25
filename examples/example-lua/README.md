### Globetrotter Lua example

This example calls the functions that the `lua` output generates and renders the texts with
[lustache](https://github.com/Olivine-Labs/lustache).

With `globetrotter`, Lua 5.1 or newer and [LuaRocks](https://luarocks.org/) installed:

```bash
globetrotter
luarocks install --tree lua_modules --deps-only example-dev-1.rockspec
eval "$(luarocks --tree lua_modules path)"
lua test.lua
lua main.lua
```

In this repository, `task example:lua` generates and tests it with the checked-out
`globetrotter`.
