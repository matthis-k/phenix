-- What the sessions that others started do now. The line in the chat, the list
-- and the status line all say it with these words.
local model = require("phenix_nvim.transcript.model")
local runtime = require("phenix_nvim.runtime")
local waiting = require("phenix_nvim.waiting")
local tool_view = require("phenix_nvim.transcript.tool_view")
require("phenix_nvim.transcript.views")

local M = {}

local BLOCKED = { ["sign-in"] = "needs a sign-in", ["usage-limit"] = "usage limit reached",
  model = "model not available", review = "a tool was interrupted" }

---@class phenix.Worker One session that another one started.
---@field id string
---@field name string
---@field kind "asks"|"blocked"|"failed"|"running"|"done" the most urgent first
---@field doing string what it does or waits for
---@field mark phenix.Chunk

local ORDER = { asks = 1, blocked = 2, failed = 3, running = 4, done = 5 }
local MARKS = {
  asks = { "◆", "DiagnosticInfo" }, blocked = { "×", "DiagnosticError" }, failed = { "×", "DiagnosticError" },
  running = { "◌", "DiagnosticWarn" }, done = { "✓", "DiagnosticOk" },
}

---@param agent phenix.Agent
---@param step? phenix.Step
---@return string kind, string doing
local function activity(agent, step)
  local state = agent.state
  if agent.asking then
    return "asks", "needs permission"
  elseif waiting.waits(agent) then
    return "blocked", "waits for usage, tries again at " .. waiting.next_try(agent)
  elseif state == "blocked" then
    return "blocked", BLOCKED[agent.blocked] or agent.problem or "blocked"
  elseif state == "running" then
    if step and step.call then
      local name, environment = model.split_title(step.call.title)
      return "running", tool_view.summary({ name = name, environment = environment, input = step.call.input,
        state = "running" })
    end
    return "running", step and step.writing and "writing" or "thinking"
  elseif state == "waiting" then
    return "running", "waiting for a free slot"
  elseif state == "stopping" or state == "switching" then
    return "running", state
  elseif agent.last == "failed" or state == "failed" then
    return "failed", agent.problem or "failed"
  end
  return "done", (agent.last == "stopped" or state == "stopped") and "stopped" or "done"
end

---@return phenix.Worker
local function describe(id, agent)
  local kind, doing = activity(agent, runtime.step and runtime.step(id))
  return { id = id, name = agent.name or id, kind = kind, doing = doing, mark = MARKS[kind] }
end

---The sessions that this one started, those that need the user first.
---@return phenix.Worker[]
function M.workers(session_id)
  local result = {}
  for id, agent in pairs(runtime.workers and runtime.workers(session_id) or {}) do
    result[#result + 1] = describe(id, agent)
  end
  table.sort(result, function(left, right)
    if ORDER[left.kind] ~= ORDER[right.kind] then return ORDER[left.kind] < ORDER[right.kind] end
    return left.name < right.name
  end)
  return result
end

---The session that directs the one that is shown, which can be itself.
---@return string?
function M.root(session_id)
  return session_id and (runtime.agent(session_id) or {}).parent or session_id
end

---How many sessions work for others, in all chats.
function M.working()
  local count = 0
  for id, agent in pairs(runtime.agents()) do
    if agent.parent and describe(id, agent).kind == "running" then count = count + 1 end
  end
  return count
end

---Files that more than one of them changed, with their names.
---@param workers phenix.Worker[]
---@return { path: string, names: string[] }[]
function M.shared_files(workers)
  local by_path, result = {}, {}
  for _, worker in ipairs(workers) do
    for _, path in ipairs(M.files(worker.id)) do
      by_path[path] = by_path[path] or {}
      table.insert(by_path[path], worker.name)
    end
  end
  for path, names in pairs(by_path) do
    if #names > 1 then
      table.sort(names)
      result[#result + 1] = { path = path, names = names }
    end
  end
  table.sort(result, function(left, right) return left.path < right.path end)
  return result
end

---The files that its commits changed.
---@return string[]
function M.files(session_id)
  local change = ((runtime.agent(session_id) or {}).published or {}).change
  local files = type(change) == "table" and change.files
  return type(files) == "table" and files or {}
end

local projections = {}

---The transcript of a session as nodes in the order they happened.
---@return table? projection
function M.transcript(session_id)
  local updates = runtime.session_projection(session_id)
  if updates == nil then
    projections[session_id] = nil
    return nil
  end
  -- A session that was loaded again has other updates.
  local known = projections[session_id]
  if known == nil or known.updates ~= updates or model.sync(known.nodes, updates) == nil then
    known = { updates = updates, nodes = model.rebuild(updates, true) }
    projections[session_id] = known
  end
  return known.nodes
end

---Hear about changes of any session.
---@param changed fun()
---@return fun() stop
function M.subscribe(changed)
  return runtime.on_event(function(kind)
    if kind == "sessions" or kind == "status" then changed() end
  end)
end

---Go to the chat of a session, and to its question if it has one.
function M.open(session_id)
  require("phenix_nvim.actions").load_session(session_id, function() runtime.focus_permission(session_id) end)
end

return M
