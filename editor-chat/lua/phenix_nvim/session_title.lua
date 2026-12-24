local M = {}

local MAX_WIDTH = 40
local names = {}
local titles = {}
local order = {}
local next_number = 0

-- One line, short enough for a tab and a list.
local function shorten(text)
  text = vim.trim(text:gsub("[%c%s]+", " "))
  if vim.fn.strdisplaywidth(text) <= MAX_WIDTH then
    return text
  end
  local short = vim.fn.strcharpart(text, 0, MAX_WIDTH - 1)
  -- Do not cut inside a word if that keeps most of the line.
  local words = short:match("^(.*%S)%s+%S*$")
  return (words ~= nil and #words * 2 > #short and words or short) .. "…"
end

---Name a session after its task or its first prompt. A name that the runtime
---gave replaces one that was guessed from a prompt, never the other way round.
---@param guessed? boolean
function M.name(session_id, text, guessed)
  if type(text) ~= "string" or (guessed and names[session_id] ~= nil) then
    return
  end
  -- Markers of references and pictures say nothing in a title.
  local name = shorten(guessed and text:gsub("%[%d+%]", ""):gsub("%[image %d+%]", "") or text)
  if name ~= "" then
    names[session_id] = name
  end
end

function M.title(session_id)
  if type(session_id) ~= "string" or session_id == "" then
    return nil
  end
  local title = titles[session_id]
  if title == nil then
    next_number = next_number + 1
    title = "session " .. next_number
    titles[session_id] = title
    order[#order + 1] = session_id
  end
  return names[session_id] or title
end

function M.ids()
  return vim.deepcopy(order)
end

function M.reset()
  names = {}
  titles = {}
  order = {}
  next_number = 0
end

return M
