-- Ask an agent to review a diff. Its findings stand at the lines that they are
-- about. They are for the user: an agent gets one only if the user makes a comment
-- of it.
local comment = require("phenix.review.comment")
local git = require("phenix.review.git")
local message = require("phenix.review.message")

local M = {}

---@class phenix.review.Remark
---@field id string
---@field severity "high"|"medium"|"low"
---@field title string
---@field text string
---@field ref? phenix.review.Ref without one it is about the whole change
---@field lost? boolean the agent named a hunk or lines that are not there
---@field done? "dismissed"|"taken" by the user

---@class phenix.review.Remarks
---@field base string
---@field commit string
---@field overview string
---@field by string
---@field remarks phenix.review.Remark[]
---@field left_out? string[] files that the agent did not get
---@field shortened? string[] files of which it got only the beginning

---@param change phenix.review.Change
---@param hunks phenix.review.Hunk[]
---@param left_out string[] files that the user does not share
---@return string prompt, string[] shortened
function M.prompt(change, hunks, left_out)
  local parts = { ("Review %s for me and call diff-review with the name %s, also if you find nothing. Look for what "
    .. "is wrong or will break: bugs, cases that are not handled, security, lost data, and tests that are missing "
    .. "for something risky. Check a suspicion in the other code if you can read it, and say in the finding what you "
    .. "could not check. Leave out praise, style and what the code does. Only report; change nothing. I put a number "
    .. "before each line of the %d hunks. Name lines by these numbers:")
    :format(change.title or change.name, message.id(change), #hunks) }
  local diff, shortened = message.diff(change, hunks, left_out, 0)
  return table.concat(vim.list_extend(parts, diff), "\n\n"), shortened
end

-- The lines that a finding names, on the side that it is about.
local function place(change, hunk, from, to)
  local lines = git.code(hunk)
  local ref = { path = hunk.path, side = "new", commit = change.commit, code = {} }
  local function whole(lost)
    if hunk.new[2] == 0 then ref.side, ref.path = "old", hunk.from or hunk.path end
    local range = hunk[ref.side]
    if range[2] > 0 then ref.first, ref.last = range[1], range[1] + range[2] - 1 end
    return ref, lost
  end
  local function is_line(value) return type(value) == "number" and value % 1 == 0 and lines[value] ~= nil end
  if is_line(from) and to == nil then to = from end
  if not is_line(from) or not is_line(to) or from > to then return whole(from ~= nil or to ~= nil) end
  local named = vim.list_slice(lines, from, to)
  if vim.iter(named):all(function(line) return line.sign == "-" end) then
    ref.side, ref.path = "old", hunk.from or hunk.path
  end
  for _, line in ipairs(named) do
    local number = line[ref.side]
    if number ~= nil then
      ref.first, ref.last = ref.first or number, number
      ref.code[#ref.code + 1] = line.text
    end
  end
  return ref, false
end

local SEVERITIES = { high = true, medium = true, low = true }

---@param change phenix.review.Change
---@param hunks phenix.review.Hunk[]
---@param published any what the session of the agent published
---@return phenix.review.Remarks? review if it is about this diff
function M.read(change, hunks, published)
  if type(published) ~= "table" or published.diff ~= message.id(change) or type(published.findings) ~= "table" then
    return nil
  end
  local function words(value) return type(value) == "string" and vim.trim(value) or "" end
  local remarks, prefix = {}, tostring(vim.uv.hrtime())
  for index, found in ipairs(published.findings) do
    local function number(value) return value ~= vim.NIL and value or nil end
    local hunk, ref, lost = number(found.hunk), nil, false
    if hunks[hunk or 0] ~= nil then
      ref, lost = place(change, hunks[hunk], number(found.from), number(found.to))
    else
      lost = hunk ~= nil
    end
    remarks[index] = { id = prefix .. "." .. index, severity = SEVERITIES[found.severity] and found.severity or "medium",
      title = words(found.title), text = words(found.text), ref = ref, lost = lost or nil }
  end
  return { base = change.base, commit = change.commit, overview = words(published.overview), remarks = remarks }
end

---The words for a comment that the user can change before anybody gets it.
---@param remark phenix.review.Remark
function M.comment(remark)
  local first = (remark.ref and comment.place(remark.ref) .. " " or "") .. remark.title
  return remark.text ~= "" and first .. "\n" .. remark.text or first
end

---@param remarks phenix.review.Remark[]
---@return integer left that the user did not decide about
function M.left(remarks)
  return #vim.tbl_filter(function(remark) return remark.done == nil end, remarks)
end

return M
