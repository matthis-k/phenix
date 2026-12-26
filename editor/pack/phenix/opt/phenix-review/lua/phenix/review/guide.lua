-- Arranges the hunks of a change by its explanation. Every hunk is in a segment
-- or in the rest, whatever the explanation says.
local M = {}

---Whether an explanation is about exactly this diff. Equal files can still have
---another base, such as after a rebase.
function M.current(found, change)
  return found.commit == change.commit and (found.base or change.base) == change.base
end

---@class phenix.review.Segment
---@field title string
---@field text string
---@field hunks integer[] indexes

-- What makes a hunk the same after others moved it.
function M.content(hunk)
  local _, stop = hunk.text:find("\n@@ [^\n]*\n")
  if stop == nil and vim.startswith(hunk.text, "@@ ") then stop = hunk.text:find("\n", 1, true) end
  local body = stop and hunk.text:sub(stop + 1) or hunk.text:gsub("\nindex [^\n]*", "")
  -- The headers say more than the lines when the mode changed, too.
  return table.concat({ hunk.path, hunk.about or "", body }, "\n")
end

local function place(hunk)
  return table.concat({ hunk.path, hunk.old[1], hunk.old[2], hunk.new[1], hunk.new[2] }, "\0")
end

---@param hunks phenix.review.Hunk[]
---@param segments { title: string, text: string, hunks: table[] }[]
---@param explained? phenix.review.Hunk[] the hunks that the explanation was
---written for, if that was another commit
---@return phenix.review.Segment[] segments, integer[] rest
function M.arrange(hunks, segments, explained)
  -- By place in the explained commit, the hunks here that are the same.
  local here = {}
  if explained == nil then
    for index, hunk in ipairs(hunks) do here[place(hunk)] = { index } end
  else
    local same = {}
    for index, hunk in ipairs(hunks) do
      local content = M.content(hunk)
      same[content] = same[content] or {}
      table.insert(same[content], index)
    end
    for _, hunk in ipairs(explained) do here[place(hunk)] = same[M.content(hunk)] end
  end
  local named, result = {}, {}
  for _, segment in ipairs(segments) do
    local own, seen = {}, {}
    for _, hunk in ipairs(segment.hunks) do
      for _, index in ipairs(here[place(hunk)] or {}) do
        if not seen[index] then own[#own + 1] = index end
        seen[index], named[index] = true, true
      end
    end
    result[#result + 1] = { title = segment.title, text = segment.text, hunks = own }
  end
  local rest = {}
  for index in ipairs(hunks) do
    if not named[index] then rest[#rest + 1] = index end
  end
  return result, rest
end

return M
