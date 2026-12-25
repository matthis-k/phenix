-- References in a prompt. A prompt carries `[1]` where the user put it and says
-- below the text what `[1]` is, so any model understands it and the transcript
-- can show the same marker after a restart. Nothing else has to be stored.
-- Quotes, places and pictures share one count.
local M = {}

local HEADING = "References:"
local QUOTES = {
  assistant = "From your earlier answer:",
  user = "From my earlier message:",
  other = "From the conversation above:",
}
local MAX_QUOTE, MAX_PATH = 24, 40
-- The model gets the pictures of a prompt in this order, without their names.
local IMAGE = "Attached image %d: %s"

---@class phenix.Reference
---@field number integer
---@field kind "quote"|"selection"|"location"|"resource"|"image"
---@field role? "assistant"|"user"|"other" who said a quote
---@field name? string of a picture
---@field image? integer which picture of its prompt it is
---@field path? string
---@field first? integer
---@field last? integer
---@field text? string the quoted passage

local function path_of(uri)
  if uri:sub(1, 7) ~= "file://" then
    return uri
  end
  -- Neither the screen nor the model needs the name of the home folder.
  return vim.fn.fnamemodify(vim.uri_to_fname(uri), ":~:.")
end

-- What a compose item refers to.
---@return phenix.Reference?
function M.from_item(item)
  if item.kind == "quote" then
    return { number = item.number, kind = "quote", role = item.role, text = item.text }
  end
  if item.kind == "image" then
    return { number = item.number, kind = "image",
      name = vim.trim((item.name or item.mime_type):gsub("[%c%s]+", " ")) }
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
  if reference.kind == "image" then
    return IMAGE:format(reference.image, reference.name)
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
  local picture, name = text:match("^Attached image (%d+): (.+)$")
  if picture ~= nil then
    return { number = number, kind = "image", image = tonumber(picture), name = name }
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

local function shorten(text, width)
  text = vim.trim((text:gsub("%s+", " ")))
  if vim.fn.strchars(text) > width then
    return vim.trim(vim.fn.strcharpart(text, 0, width - 1)) .. "…"
  end
  return text
end

---How a reference is named in one line of the prompt and of the transcript.
---@param reference phenix.Reference
function M.label(reference)
  if reference.kind == "image" then
    return reference.name
  end
  if reference.kind ~= "quote" then
    return heading(reference)
  end
  return "“" .. shorten(reference.text or "", 60) .. "”"
end

---What stands in the text for a reference. Works for compose items too.
---@param reference { number: integer }
function M.marker(reference)
  return string.format("[%d]", reference.number)
end

---What is shown behind a marker, so that it says something without a look at
---its definition. It is not part of the text.
---@param reference phenix.Reference
function M.hint(reference)
  local label = M.label(reference)
  if reference.kind == "quote" then
    label = "“" .. shorten(reference.text or "", MAX_QUOTE) .. "”"
  elseif vim.fn.strchars(label) > MAX_PATH then
    -- The end of a path says more than its beginning.
    label = "…" .. vim.fn.strcharpart(label, vim.fn.strchars(label) - MAX_PATH + 1)
  end
  return "(" .. label .. ")"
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
    elseif reference ~= nil then
      if segment.kind == "image" then
        images[#images + 1] = segment
        reference.image = #images
      end
      references[#references + 1] = reference
      body[#body + 1] = M.marker(reference)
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
      lines[#lines + 1] = M.marker(reference) .. " " .. title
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
