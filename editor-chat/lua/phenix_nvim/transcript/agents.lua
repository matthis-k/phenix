-- The work with agents after a prompt, in one line of the chat: how many work and
-- what they do. The list and the timeline have the rest.
local rows = require("phenix_nvim.ui.rows")
local theme = require("phenix_nvim.transcript.theme")

local M = {}

---@param group table the node
---@param projection table that it is part of
---@param workers phenix.Worker[]
---@return phenix.Row[]
function M.rows(group, projection, workers, width)
  local by_name, names = {}, {}
  for _, worker in ipairs(workers) do
    by_name[worker.name] = worker
  end
  for _, id in ipairs(group.children) do
    local child = projection.nodes[id]
    -- A start that failed made no agent.
    if child.agent and not (child.name == "agent-start" and child.state == "failed") then
      names[child.agent] = true
    end
  end

  -- What an agent does now belongs to the last prompt that it works for. One that
  -- the host does not know yet is not open.
  local count, busy = { running = 0, done = 0 }, {}
  for name in pairs(names) do
    local worker = projection.latest[name] == group.id and by_name[name]
    local kind = worker and worker.kind or "done"
    count[kind] = (count[kind] or 0) + 1
  end
  for _, worker in ipairs(workers) do
    if names[worker.name] and projection.latest[worker.name] == group.id and worker.kind ~= "done" then
      busy[#busy + 1] = worker
    end
  end

  local row = { { " ▸ ", "PhenixToolMarker" }, { "Subagents  ", "PhenixAgentTitle" }, fill = "PhenixAgents" }
  local function name(worker)
    return { worker.name, theme.agent(projection.started[worker.name]) }
  end
  local function add(...)
    if #row > 2 then row[#row + 1] = { " · ", "PhenixMuted" } end
    vim.list_extend(row, { ... })
  end
  -- Who needs the user, by name, then how many work and what they do.
  for _, worker in ipairs(busy) do
    if worker.kind ~= "running" then
      add({ worker.mark[1] .. " ", worker.mark[2] }, name(worker), { " " .. worker.doing, worker.mark[2] })
    end
  end
  if count.running > 0 then add({ count.running .. " running", "DiagnosticWarn" }) end
  if count.done > 0 then add({ count.done .. " done", "DiagnosticOk" }) end
  local first = true
  for _, worker in ipairs(busy) do
    if worker.kind == "running" then
      vim.list_extend(row, { { first and "   " or " · ", "PhenixMuted" }, name(worker), { ": " .. worker.doing, "PhenixMuted" } })
      first = false
    end
  end
  return { rows.fit(row, math.max(20, width or 80)) }
end

return M
