-- Ask an agent to explain a diff.
local git = require("phenix.review.git")
local message = require("phenix.review.message")
local split = require("phenix.review.split").split

local M = {}

-- Lines of longer hunks have numbers, so that the agent can name some of them.
local NUMBERED = 20

---@param change phenix.review.Change
---@param hunks phenix.review.Hunk[]
---@param left_out string[] files that the user does not share
function M.prompt(change, hunks, left_out)
  local parts = { ("Explain %s to me, so that I can review it. Call diff-explain with the name %s. Its %d hunks:")
    :format(change.title or change.name, message.id(change), #hunks) }
  if vim.iter(hunks):any(function(hunk)
    return #git.code(hunk) > NUMBERED and not vim.list_contains(left_out, hunk.path)
  end) then
    parts[#parts + 1] = "In long hunks I put a number before each line. If such a hunk does several things, name its "
      .. "parts by their first and last numbers instead of the whole hunk, so that I see each beside its own text. "
      .. "Together the parts must have all changed lines."
  end
  return table.concat(vim.list_extend(parts, (message.diff(change, hunks, left_out, NUMBERED))), "\n\n")
end

---@param change phenix.review.Change
---@param hunks phenix.review.Hunk[]
---@param published any what the session of the agent published
---@param left_out string[] files that the agent did not see, so it cannot have explained them
---@return table? guide if it is about this diff
function M.guide(change, hunks, published, left_out)
  if type(published) ~= "table" or published.diff ~= message.id(change) or type(published.segments) ~= "table" then return nil end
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
