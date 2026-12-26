-- Cuts a hunk into smaller ones, for an explanation of what each does. They have
-- all lines of the hunk, in its order, or it stays whole.
local git = require("phenix.review.git")

local M = {}

---@param hunk phenix.review.Hunk
---@param after integer[] numbers of lines, as `git.code` lists them, that end a part
---@return phenix.review.Hunk[] parts the hunk itself if it cannot be cut
function M.split(hunk, after)
  local headers, title, lines, ending = "", nil, {}, math.huge
  for line in hunk.text:gmatch("[^\n]*\n") do
    if title == nil then
      if git.sides(line) then title = line:match("^@@ .- @@(.*)$") else headers = headers .. line end
    elseif vim.startswith(line, "\\") then
      -- Whether a file ends with a newline is about both sides, so they stay together.
      lines[#lines], ending = lines[#lines] .. line, math.min(ending, #lines)
    else
      lines[#lines + 1] = line
    end
  end
  local wanted = {}
  for _, number in ipairs(after) do wanted[number] = number < ending or nil end
  -- By their last lines. Lines around a change go with the next one.
  local ends, changed = {}, false
  for number, line in ipairs(lines) do
    changed = changed or not vim.startswith(line, " ")
    if changed and wanted[number] and number < #lines then ends[#ends + 1], changed = number, false end
  end
  if not changed then ends[#ends] = nil end
  ends[#ends + 1] = #lines
  if #ends < 2 then return { hunk } end

  local parts, first = {}, 1
  -- Git counts from the line before if a side has none.
  local old, new = hunk.old[1] + (hunk.old[2] == 0 and 1 or 0), hunk.new[1] + (hunk.new[2] == 0 and 1 or 0)
  for index, last in ipairs(ends) do
    local removed, added = 0, 0
    for number = first, last do
      local sign = lines[number]:sub(1, 1)
      removed, added = removed + (sign == "+" and 0 or 1), added + (sign == "-" and 0 or 1)
    end
    local part = { path = hunk.path, from = hunk.from, first = first, last = last, part = { index, #ends },
      old = { removed > 0 and old or old - 1, removed }, new = { added > 0 and new or new - 1, added } }
    part.text = (index == 1 and headers or "") .. ("@@ -%d,%d +%d,%d @@%s"):format(part.old[1], removed, part.new[1], added, title)
      .. table.concat(lines, "", first, last)
    parts[index] = git.finish(part)
    first, old, new = last + 1, old + removed, new + added
  end
  return parts
end

return M
