-- Ask an agent to explain a diff. The message has the diff, because the agent may
-- not read files without the user. Its answer names hunks, or lines in them, by
-- number and cannot change what the page shows.
local git = require("phenix.review.git")
local split = require("phenix.review.split").split

local M = {}

-- Of all hunks together. A model cannot take any amount.
local LIMIT = 96 * 1024
-- Lines of longer hunks have numbers, so that the agent can name some of them.
local NUMBERED = 20

local function text_of(hunk)
  local code = git.code(hunk)
  if #code <= NUMBERED then return hunk.text end
  local number, inside = 0, false
  return (hunk.text:gsub("[^\n]*\n", function(line)
    if not inside then
      inside = git.sides(line) ~= nil
    elseif not vim.startswith(line, "\\") then
      number = number + 1
      return ("%d %s"):format(number, line)
    end
  end))
end

---@param change phenix.review.Change
function M.id(change) return vim.fn.sha256(change.base .. "\0" .. change.commit):sub(1, 12) end

---@param change phenix.review.Change
---@param hunks phenix.review.Hunk[]
---@param left_out string[] files that the user does not share
function M.prompt(change, hunks, left_out)
  local texts, total = {}, 0
  for index, hunk in ipairs(hunks) do
    texts[index] = vim.list_contains(left_out, hunk.path) and "[not shared]" or text_of(hunk)
    total = total + #texts[index]
  end
  local most = total > LIMIT and math.max(200, math.floor(LIMIT / #hunks)) or total
  local parts = { ("Explain %s to me, so that I can review it. Call diff-explain with the name %s. Its %d hunks:")
    :format(change.title or change.name, M.id(change), #hunks) }
  if vim.iter(texts):any(function(text) return text:find("\n1 [ +-]") ~= nil end) then
    parts[#parts + 1] = "In long hunks I put a number before each line. If such a hunk does several things, name its "
      .. "parts by their first and last numbers instead of the whole hunk, so that I see each beside its own text. "
      .. "Together the parts must have all changed lines."
  end
  if #left_out > 0 then
    parts[#parts + 1] = ("I do not share these files with you, so do not read them, and leave their hunks out: %s")
      :format(table.concat(left_out, ", "))
  end
  if change.context == false then
    parts[#parts + 1] = "The code of this diff is not here. Do not look for it, and say what you cannot know."
  end
  if change.kind == nil then
    parts[#parts + 1] = ("Your files do not have this change. It is on the branch %s."):format(change.branch)
  end
  for index, hunk in ipairs(hunks) do
    local text = texts[index]
    if #text > most then
      text = text:sub(1, most + vim.str_utf_end(text, most))
      text = ("%s\n[%d bytes left out]"):format(text, #texts[index] - #text)
    end
    local fence = "```"
    while text:find(fence, 1, true) do fence = fence .. "`" end
    parts[#parts + 1] = ("[%d] %s%s\n%sdiff\n%s\n%s"):format(index, hunk.path, hunk.about and ", " .. hunk.about or "",
      fence, (text:gsub("\n$", "")), fence)
  end
  return table.concat(parts, "\n\n")
end

---@param change phenix.review.Change
---@param hunks phenix.review.Hunk[]
---@param published any what the session of the agent published
---@param left_out string[] files that the agent did not see, so it cannot have explained them
---@return table? guide if it is about this diff
function M.guide(change, hunks, published, left_out)
  if type(published) ~= "table" or published.diff ~= M.id(change) or type(published.segments) ~= "table" then return nil end
  local function words(value) return type(value) == "string" and value or "" end
  local function list(value) return type(value) == "table" and value or {} end
  local function shared(number)
    return hunks[number] ~= nil and not vim.list_contains(left_out, hunks[number].path)
  end
  -- Where each hunk is cut, and which of its lines a part names. One wrong number,
  -- and it stays whole.
  local named = {}
  for _, segment in ipairs(published.segments) do
    for _, part in ipairs(list(segment.parts)) do
      if shared(part.hunk) then
        local own, count = named[part.hunk] or { after = {}, lines = {} }, #git.code(hunks[part.hunk])
        named[part.hunk] = own
        local function is_line(value) return type(value) == "number" and value % 1 == 0 and value >= 1 and value <= count end
        if is_line(part.from) and is_line(part.to) and part.from <= part.to then
          vim.list_extend(own.after, { part.from - 1, part.to })
          for line = part.from, part.to do own.lines[line] = true end
        else
          own.wrong = true
        end
      end
    end
  end
  local cuts = {}
  for number, own in pairs(named) do
    local hunk = hunks[number]
    own.pieces = split(hunk, own.wrong and {} or own.after)
    if #own.pieces > 1 then
      cuts[#cuts + 1] = { path = hunk.path, old = hunk.old, new = hunk.new,
        after = vim.tbl_map(function(piece) return piece.last end, own.pieces) }
    end
  end
  local segments = {}
  for _, segment in ipairs(published.segments) do
    local own = {}
    local function add(piece) own[#own + 1] = { path = piece.path, old = piece.old, new = piece.new } end
    for _, number in ipairs(list(segment.hunks)) do
      if shared(number) then vim.tbl_map(add, named[number] and named[number].pieces or { hunks[number] }) end
    end
    for _, part in ipairs(list(segment.parts)) do
      for _, piece in ipairs(shared(part.hunk) and named[part.hunk].pieces or {}) do
        -- It counts as explained only if no changed line in it is left out.
        local here, all = false, not named[part.hunk].wrong
        for index, line in ipairs(git.code(piece)) do
          local at = (piece.first or 1) + index - 1
          if line.sign ~= " " then
            all = all and named[part.hunk].lines[at] == true
            here = here or all and at >= part.from and at <= part.to
          end
        end
        if here and all then add(piece) end
      end
    end
    segments[#segments + 1] = { title = words(segment.title), text = words(segment.text), hunks = own }
  end
  return { base = change.base, commit = change.commit, overview = words(published.overview), segments = segments,
    cuts = cuts }
end

return M
