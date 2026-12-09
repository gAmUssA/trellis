-- A minimal init.lua that loads trellis's actions, for `rex config check rex/example-init.lua`.
local here = debug.getinfo(1, "S").source:match("^@(.*)/[^/]*$") or "."
package.path = package.path .. ";" .. here .. "/?.lua"
require("trellis").setup{ bin = here .. "/../target/release/trellis", key = "shift+cmd+b" }
