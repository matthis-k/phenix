-- References in a prompt. A prompt carries `[1]` where the user put it and says
-- below the text what `[1]` is, so any model understands it and the transcript
-- can show the same marker after a restart. Nothing else has to be stored.
local M = {}

local HEADING = "References:"
local QUOTES = {
  assistant = "From your earlier answer:",
  user = "From my earlier message:",
  other = "From the conversation above:",
}

---@class phenix.Reference
---@field number integer
---@field kind "quote"|"selection"|"location"|"resource"
---@field role? "assistant"|"user"|"other" who said a quote
---@field path? string
---@field first? integer
---@field last? integer
---@field text? string the quoted passage

local function path_of(uri)
  if uri:sub(1, 7) ~= "file://" then
    return uri
  end
  return vim.fn.fnamemodify(vim.uri_to_fname(uri), ":.")
end

-- What a compose item refers to.
---@return phenix.Reference?
function M.from_item(item)
  if item.kind == "quote" then
    return { number = item.number, kind = "quote", role = item.role, text = item.text }
  end
  local source = item.source
  if type(source) ~= "table" or type(source.uri) ~= "string" then
    return nil
  end
  local path = path_of(source.uri)
  if item.kind == "selection" then
    return { number = item.number, kind = "selection", path = path, text = item.snapshot,
      first = source.start_line + 1, last = source.end_line + 1 }
  end
  if item.kind == "location" then
    return { number = item.number, kind = "location", path = path, first = source.line + 1 }
  end
  if item.kind == "resource" then
    return { number = item.number, kind = "resource", path = path, text = item.snapshot }
  end
  return nil
end

local function heading(reference)
  if reference.kind == "quote" then
    return QUOTES[reference.role] or QUOTES.other
  end
  if reference.first == nil then
    return reference.path
  end
  if reference.last == nil or reference.last == reference.first then
    return reference.path .. ":" .. reference.first
  end
  return string.format("%s:%d-%d", reference.path, reference.first, reference.last)
end

local function parse_heading(number, text)
  for role, wording in pairs(QUOTES) do
    if text == wording then
      return { number = number, kind = "quote", role = role }
    end
  end
  text = text:gsub(":$", "")
  local path, first, last = text:match("^(.+):(%d+)%-(%d+)$")
  if path ~= nil then
    return { number = number, kind = "selection", path = path,
      first = tonumber(first), last = tonumber(last) }
  end
  path, first = text:match("^(.+):(%d+)$")
  if path ~= nil then
    return { number = number, kind = "location", path = path, first = tonumber(first) }
  end
  return { number = number, kind = "resource", path = text }
end

---How a reference is named in one line of the prompt and of the transcript.
---@param reference phenix.Reference
function M.label(reference)
  if reference.kind ~= "quote" then
    return heading(reference)
  end
  local line = vim.trim((reference.text or ""):gsub("%s+", " "))
  if vim.fn.strchars(line) > 60 then
    line = vim.fn.strcharpart(line, 0, 59) .. "…"
  end
  return "“" .. line .. "”"
end

---Turn the parts of a draft into the text and the pictures that are sent.
---@param segments table[]
---@return table[]
function M.compile(segments)
  local body, references, images = {}, {}, {}
  for _, segment in ipairs(segments) do
    local reference = segment.number ~= nil and M.from_item(segment) or nil
    if segment.kind == "text" then
      body[#body + 1] = segment.text
    elseif segment.kind == "image" then
      -- The model gets the pictures in this order, without their names.
      images[#images + 1] = segment
      body[#body + 1] = string.format("[image %d]", #images)
    elseif reference ~= nil then
      references[#references + 1] = reference
      body[#body + 1] = string.format("[%d]", reference.number)
    else
      return segments
    end
  end
  local text = vim.trim(table.concat(body))
  if #references > 0 then
    local lines = { text, "", HEADING }
    for _, reference in ipairs(references) do
      local quoted = type(reference.text) == "string" and reference.text ~= ""
      local title = heading(reference)
      if quoted and title:sub(-1) ~= ":" then
        title = title .. ":"
      end
      lines[#lines + 1] = string.format("[%d] %s", reference.number, title)
      for _, line in ipairs(quoted and vim.split(reference.text, "\n", { plain = true }) or {}) do
        lines[#lines + 1] = line == "" and ">" or "> " .. line
      end
    end
    text = table.concat(lines, "\n")
  end
  local result = {}
  if text ~= "" then
    result[1] = { kind = "text", text = text }
  end
  vim.list_extend(result, images)
  return result
end

---Split a sent prompt into what the user wrote and its references.
---@param text string
---@return string body
---@return phenix.Reference[]
function M.parse(text)
  local lines = vim.split(text, "\n", { plain = true })
  local at
  for index = #lines, 2, -1 do
    if lines[index] == HEADING and lines[index - 1] == "" then
      at = index
      break
    end
  end
  if at == nil or lines[at + 1] == nil then
    return text, {}
  end
  local references, quotes = {}, {}
  for index = at + 1, #lines do
    local line = lines[index]
    local number, title = line:match("^%[(%d+)%] (.+)$")
    if number ~= nil then
      references[#references + 1] = parse_heading(tonumber(number), title)
      quotes[#references] = {}
    elseif #references > 0 and (line == ">" or line:sub(1, 2) == "> ") then
      table.insert(quotes[#references], line:sub(3))
    else
      return text, {}
    end
  end
  for index, quote in ipairs(quotes) do
    if #quote > 0 then
      references[index].text = table.concat(quote, "\n")
    end
  end
  return table.concat(lines, "\n", 1, at - 2), references
end

return M
