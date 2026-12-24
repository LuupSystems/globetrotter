local json = require("dkjson")
local lustache = require("lustache")

local M = {}

---Reads the generated texts of a language.
---@param language string
function M.load(language)
  local file = assert(io.open("generated/" .. language .. ".json", "rb"))
  local texts = json.decode(file:read("*a")).translations
  file:close()
  return texts
end

---Returns the text of a message.
---@param message globetrotter.Message
---@return string
function M.render(texts, message)
  local text = texts[message.key]
  return text.literal or lustache:render(text.template, message.arguments)
end

return M
