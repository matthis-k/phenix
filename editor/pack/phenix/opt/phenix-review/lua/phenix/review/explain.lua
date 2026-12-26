-- Ask the current chat to explain a diff that no agent made. The message has the
-- diff, because the agent may not read files without the user. Its answer names
-- hunks by number and cannot change what the page shows.
local M = {}

-- Of all hunks together. A model cannot take any amount.
local LIMIT = 96 * 1024

---@param change phenix.review.Change
function M.id(change) return vim.fn.sha256(change.base .. "\0" .. change.commit):sub(1, 12) end

---@param change phenix.review.Change
---@param hunks phenix.review.Hunk[]
function M.prompt(change, hunks)
  local total = 0
  for _, hunk in ipairs(hunks) do total = total + #hunk.text end
  local most = total > LIMIT and math.max(200, math.floor(LIMIT / #hunks)) or total
  local parts = { ("Explain %s to me, so that I can review it. Call diff-explain with the name %s. Its %d hunks:")
    :format(change.title or change.name, M.id(change), #hunks) }
  for index, hunk in ipairs(hunks) do
    local text = hunk.text
    if #text > most then
      text = text:sub(1, most + vim.str_utf_end(text, most))
      text = ("%s\n[%d bytes left out]"):format(text, #hunk.text - #text)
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
---@param published any what the session of the chat published
---@return table? guide if it is about this diff
function M.guide(change, hunks, published)
  if type(published) ~= "table" or published.diff ~= M.id(change) or type(published.segments) ~= "table" then return nil end
  local function words(value) return type(value) == "string" and value or "" end
  local segments = {}
  for _, segment in ipairs(published.segments) do
    local own = {}
    for _, number in ipairs(type(segment.hunks) == "table" and segment.hunks or {}) do
      local hunk = hunks[number]
      if hunk ~= nil then own[#own + 1] = { path = hunk.path, old = hunk.old, new = hunk.new } end
    end
    segments[#segments + 1] = { title = words(segment.title), text = words(segment.text), hunks = own }
  end
  return { base = change.base, commit = change.commit, overview = words(published.overview), segments = segments }
end

return M
