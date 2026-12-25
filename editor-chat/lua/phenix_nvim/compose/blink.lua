-- The files of the project as a source of blink.cmp, only in prompts.
local files = require("phenix_nvim.compose.files")

local Source = {}
Source.__index = Source

function Source.new()
  return setmetatable({}, Source)
end

function Source:enabled()
  return vim.b.phenix_compose == true
end

function Source:get_trigger_characters()
  return { "@", "/", ".", "-" }
end

function Source:get_completions(context, callback)
  local row, column = context.cursor[1] - 1, context.cursor[2]
  local first, path = files.typed(context.line:sub(1, column))
  if first == nil then
    callback({ items = {}, is_incomplete_forward = true, is_incomplete_backward = true })
    return
  end
  local cancelled = false
  files.find(path, function(found)
    if cancelled then return end
    local items = {}
    for index, name in ipairs(found) do
      items[index] = {
        label = name,
        kind = vim.lsp.protocol.CompletionItemKind.File,
        sortText = string.format("%03d", index),
        textEdit = { newText = name, range = {
          start = { line = row, character = first },
          ["end"] = { line = row, character = column },
        } },
      }
    end
    callback({ items = items, is_incomplete_forward = true, is_incomplete_backward = true })
  end)
  return function() cancelled = true end
end

return Source
