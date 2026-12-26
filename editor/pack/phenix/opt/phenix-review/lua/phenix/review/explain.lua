-- Ask an agent to explain a diff. The message has the diff, because the agent may
-- not read files without the user. Its answer names
-- hunks by number and cannot change what the page shows.
local M = {}

-- Of all hunks together. A model cannot take any amount.
local LIMIT = 96 * 1024

---@param change phenix.review.Change
function M.id(change) return vim.fn.sha256(change.base .. "\0" .. change.commit):sub(1, 12) end

---@param change phenix.review.Change
---@param hunks phenix.review.Hunk[]
---@param left_out string[] files that the user does not share
function M.prompt(change, hunks, left_out)
  local texts, total = {}, 0
  for index, hunk in ipairs(hunks) do
    texts[index] = vim.list_contains(left_out, hunk.path) and "[not shared]" or hunk.text
    total = total + #texts[index]
  end
  local most = total > LIMIT and math.max(200, math.floor(LIMIT / #hunks)) or total
  local parts = { ("Explain %s to me, so that I can review it. Call diff-explain with the name %s. Its %d hunks:")
    :format(change.title or change.name, M.id(change), #hunks) }
  if #left_out > 0 then
    parts[#parts + 1] = ("I do not share these files with you, so do not read them, and leave their hunks out: %s")
      :format(table.concat(left_out, ", "))
  end
  if change.context == false then
    parts[#parts + 1] = "The code of this diff is not here. Do not look for it, and say what you cannot know."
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
  local segments = {}
  for _, segment in ipairs(published.segments) do
    local own = {}
    for _, number in ipairs(type(segment.hunks) == "table" and segment.hunks or {}) do
      local hunk = hunks[number]
      if hunk ~= nil and not vim.list_contains(left_out, hunk.path) then own[#own + 1] = { path = hunk.path, old = hunk.old, new = hunk.new } end
    end
    segments[#segments + 1] = { title = words(segment.title), text = words(segment.text), hunks = own }
  end
  return { base = change.base, commit = change.commit, overview = words(published.overview), segments = segments }
end

return M
