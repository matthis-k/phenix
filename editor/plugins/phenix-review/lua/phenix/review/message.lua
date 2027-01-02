-- A diff as part of a message to an agent. The message has the diff, because the
-- agent may not read files without the user. Its answer names hunks and lines by
-- number, so it cannot change what the page shows.
local git = require("phenix.review.git")

local M = {}

-- Of all hunks together. A model cannot take any amount.
local LIMIT = 96 * 1024

---The name of a diff, by which its answer is known.
---@param change phenix.review.Change
function M.id(change) return vim.fn.sha256(change.base .. "\0" .. change.commit):sub(1, 12) end

local function with_numbers(hunk)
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
---@param hunks phenix.review.Hunk[]
---@param left_out string[] files that the user does not share
---@param numbered integer lines of longer hunks have numbers
---@return string[] parts of the message: what the agent must know, then every hunk
---@return string[] shortened paths of hunks that did not fit
function M.diff(change, hunks, left_out, numbered)
  local texts, total = {}, 0
  for index, hunk in ipairs(hunks) do
    texts[index] = vim.list_contains(left_out, hunk.path) and "[not shared]"
      or #git.code(hunk) > numbered and with_numbers(hunk) or hunk.text
    total = total + #texts[index]
  end
  local most = total > LIMIT and math.max(200, math.floor(LIMIT / #hunks)) or total
  local parts, shortened = {}, {}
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
      if not vim.list_contains(shortened, hunk.path) then shortened[#shortened + 1] = hunk.path end
    end
    local fence = "```"
    while text:find(fence, 1, true) do fence = fence .. "`" end
    parts[#parts + 1] = ("[%d] %s%s\n%sdiff\n%s\n%s"):format(index, hunk.path, hunk.about and ", " .. hunk.about or "",
      fence, (text:gsub("\n$", "")), fence)
  end
  return parts, shortened
end

return M
