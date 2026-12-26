-- The changes of agents that wait for the user's judgment. Agents tell which
-- there are; Git tells whether the user already merged or dropped one.
local git = require("phenix.review.git")
local record = require("phenix.review.record")

local M = {}

---@class phenix.review.Change
---@field name string
---@field project string
---@field branch string
---@field base string
---@field commit string or a tree, or the hash of a patch
---@field session? string the session that made it
---@field directory? string its worktree
---@field running boolean
---@field outcome? string
---@field findings { id: string, by: string, text: string, open: boolean, commit: string }[]
---@field checks { name: string, passed: boolean }[]
---@field reply? { session: string, intro: string }
---@field kind? "range"|"uncommitted"|"patch" what cannot be merged or deleted here
---@field title? string for the comments, if no agent made it
---@field context? boolean|"ask" whether the code is at hand, so an agent can work on it
---@field ai? boolean|"ask" whether the current chat may get comments, if no agent made it
---@field untracked? string[] files that Git does not know
---@field state? string how a patch relates to the files
---@field again? fun(): phenix.review.Change?, string? find it once more
---@field hunks? phenix.review.Hunk[] of a patch
---@field texts? { old: table<string, string[]>, new: table<string, string[]> } the same
---@field text? string what a patch has besides diffs
---@field guide? { commit: string, overview: string, segments: table[] }

-- Why the work on it ended, for the queue.
M.OUTCOMES = {
  agreed = "both models approve",
  undecided = "the models disagree",
  failed = "its work failed",
  stopped = "its work was stopped",
}

local function plain(value)
  if value == vim.NIL then return nil end
  if type(value) ~= "table" then return value end
  local result = {}
  for key, item in pairs(value) do result[key] = plain(item) end
  return result
end

---@return phenix.review.Change?
local function read(session, agent)
  local change = plain((agent.published or {}).change)
  if type(change) ~= "table" then return nil end
  for _, field in ipairs({ "name", "project", "branch", "base", "commit" }) do
    if type(change[field]) ~= "string" then return nil end
  end
  if not change.base:match("^%x+$") or not change.commit:match("^%x+$") then return nil end
  change.session, change.running = session, change.running == true
  change.findings, change.checks = change.findings or {}, change.checks or {}
  return change
end

---@return phenix.review.Change[] also those that somebody still works on
function M.all()
  local found, runtime = pcall(require, "phenix_nvim.runtime")
  if not found or runtime.agents == nil then return {} end
  local changes = {}
  for session, agent in pairs(runtime.agents()) do
    changes[#changes + 1] = read(session, agent)
  end
  table.sort(changes, function(a, b) return a.branch < b.branch end)
  return changes
end

-- By branch: the change and when it came up.
local waiting = {}
local generation, signature = 0, nil

---Find out what waits now. `force` also when the agents told nothing new.
---@param done fun() called if that may have changed
function M.update(force, done)
  local changes = vim.tbl_filter(function(change) return not change.running end, M.all())
  local now = {}
  for _, change in ipairs(changes) do now[#now + 1] = change.branch .. change.commit .. (change.outcome or "") end
  now = table.concat(now, "\n")
  if not force and now == signature then return end
  signature, generation = now, generation + 1
  local mine, projects = generation, {}
  for _, change in ipairs(changes) do projects[change.project] = true end
  local left, open = vim.tbl_count(projects), {}
  local function finish()
    if mine ~= generation then return end
    local before = waiting
    waiting = {}
    for _, change in ipairs(changes) do
      if open[change.project .. "\0" .. change.branch] and record.read(change).sent ~= change.commit then
        local known = before[change.branch]
        local since = known and known.change.commit == change.commit and known.since or os.time()
        waiting[change.branch] = { change = change, since = since }
      end
    end
    done()
  end
  if left == 0 then finish() end
  for project in pairs(projects) do
    vim.system({ "git", "-C", project, "for-each-ref", "--no-merged=HEAD", "--format=%(refname:lstrip=2)",
      "refs/heads/" }, {}, vim.schedule_wrap(function(result)
      for branch in (result.stdout or ""):gmatch("[^\n]+") do open[project .. "\0" .. branch] = true end
      left = left - 1
      if left == 0 then finish() end
    end))
  end
end

---@return phenix.review.Change[] those that wait, oldest first
function M.waiting()
  local entries = vim.tbl_values(waiting)
  table.sort(entries, function(a, b)
    if a.since ~= b.since then return a.since < b.since end
    return a.change.branch < b.change.branch
  end)
  return vim.tbl_map(function(entry) return entry.change end, entries)
end

---@return phenix.QueueItem[]
function M.items()
  local items = {}
  for _, entry in pairs(waiting) do
    local change = entry.change
    items[#items + 1] = {
      key = ("change/%s/%s"):format(change.branch, change.commit),
      rank = 30, since = entry.since, glyph = "±", highlight = "DiagnosticWarn", title = change.name,
      reason = table.concat({ "review its change", M.OUTCOMES[change.outcome] }, " · "),
      open = function() require("phenix.review").open(change) end,
    }
  end
  return items
end

return M
