-- The Phenix sessions that wait for the user.
local M = {}

-- What a started session finishes or fails at goes to the session that started
-- it. A question or a block needs the user in either case.
local BLOCKED = {
  ["sign-in"] = "sign-in needed",
  ["usage-limit"] = "usage limit reached",
  model = "model not available",
  review = "a tool was interrupted",
}
local KINDS = {
  asking = { rank = 10, glyph = "◆", highlight = "DiagnosticInfo" },
  blocked = { rank = 20, glyph = "×", highlight = "DiagnosticError" },
  failed = { rank = 40, glyph = "×", highlight = "DiagnosticError" },
  finished = { rank = 50, glyph = "●", highlight = "DiagnosticOk" },
}

local ENDED = { failed = "failed", complete = "finished" }

-- Per session: what it waits with, since when, whether it was working, and how
-- that ended if the user has not seen it.
---@type table<string, { kind?: string, since: integer, count: integer, busy: boolean, ended?: string }>
local known = {}
local focused = true

local function busy(agent)
  return agent.state == "running" or agent.state == "stopping"
end

local function shown(session_id)
  if not focused then return false end
  local sidebar = require("phenix_nvim.sidebar")
  for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    local surface = sidebar.surface_for_window(win)
    if surface ~= nil and surface.session_id == session_id then return true end
  end
  return false
end

local function kind_of(session_id, agent, entry)
  if agent.asking then return "asking" end
  if agent.state == "blocked" then return "blocked" end
  if entry.ended ~= nil and shown(session_id) then entry.ended = nil end
  return entry.ended
end

---Note the end of turns. Call it for every event, because a short turn may be
---over before `update` runs.
function M.track()
  local runtime = require("phenix_nvim.runtime")
  for session_id, agent in pairs(runtime.agents()) do
    local entry = known[session_id] or { since = 0, count = 0, busy = false }
    known[session_id] = entry
    if busy(agent) then
      entry.busy, entry.ended = true, nil
    elseif entry.busy then
      entry.busy = false
      -- What works for a plugin reports to that plugin.
      local reports = agent.parent ~= nil or runtime.is_background and runtime.is_background(session_id)
      entry.ended = not reports and ENDED[agent.last] or nil
    end
  end
end

---Find out what waits now. Returns whether that changed.
function M.update()
  M.track()
  local changed = false
  local agents = require("phenix_nvim.runtime").agents()
  for session_id in pairs(known) do
    if agents[session_id] == nil then
      changed = changed or known[session_id].kind ~= nil
      known[session_id] = nil
    end
  end
  for session_id, agent in pairs(agents) do
    local entry = known[session_id]
    local kind = kind_of(session_id, agent, entry)
    if kind ~= entry.kind then
      entry.kind, entry.since, entry.count = kind, os.time(), entry.count + 1
      changed = true
    end
  end
  return changed
end

function M.set_focused(value)
  focused = value
end

local function open(session_id)
  local runtime = require("phenix_nvim.runtime")
  require("phenix_nvim.actions").load_session(session_id, function()
    -- The question lies above the chat that it is about.
    runtime.focus_permission(session_id)
  end)
end

---@return phenix.QueueItem[]
function M.items()
  local agents = require("phenix_nvim.runtime").agents()
  local title = require("phenix_nvim.session_title").title
  local items = {}
  for session_id, entry in pairs(known) do
    local agent = agents[session_id]
    if entry.kind ~= nil and agent ~= nil then
      local kind = KINDS[entry.kind]
      local reason = entry.kind == "asking" and "waits for your approval"
        or entry.kind == "blocked" and (BLOCKED[agent.blocked] or agent.problem or "blocked")
        or entry.kind == "failed" and (agent.problem or "its last turn failed")
        or "finished"
      if agent.parent ~= nil then reason = reason .. " · for " .. title(agent.parent) end
      items[#items + 1] = {
        key = ("session/%s/%d"):format(session_id, entry.count),
        rank = kind.rank, glyph = kind.glyph, highlight = kind.highlight, since = entry.since,
        title = title(session_id), reason = reason,
        open = function() open(session_id) end,
      }
    end
  end
  return items
end

return M
