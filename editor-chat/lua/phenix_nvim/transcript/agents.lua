-- The agents that a session started, as one line of the transcript. Opened, it
-- lists the agents and what went back and forth.
local rows = require("phenix_nvim.transcript.rows")
local tool_view = require("phenix_nvim.transcript.tool_view")

local M = {}

---@param agent? phenix.Agent
---@return phenix.Chunk mark
---@return string words
local function state_of(agent)
  local state = agent and agent.state
  if state == nil or state == "stored" then
    return { "○", "Comment" }, "closed"
  elseif agent.asking then
    return { "◆", "DiagnosticInfo" }, "waits for you"
  elseif state == "blocked" then
    return { "×", "DiagnosticError" }, "blocked"
  elseif state == "running" then
    return { "◌", "DiagnosticWarn" }, "working"
  elseif state ~= "idle" then
    return { "◌", "DiagnosticWarn" }, state
  elseif agent.last == "failed" then
    return { "×", "DiagnosticError" }, "failed"
  end
  return { "●", "DiagnosticOk" }, "idle"
end

-- The name of the agent that a call or a report is about.
local function name_of(child)
  if child.kind == "message" then
    return child.origin.name
  end
  return type(child.input) == "table" and child.input.name or nil
end

-- The host puts a line before the report. The arrow and the name say the same.
local function report(node)
  return (node.text:gsub("^Report from agent [^\n:]+:%s*\n\n", ""))
end

---@return phenix.Row
local function child_row(child, mode)
  if child.kind == "message" then
    return { { "← ", "PhenixAgentMark" }, { name_of(child), "PhenixAgentName" },
      { mode == "compact" and "  " .. rows.preview(report(child)) or "" } }
  end
  local row = tool_view.header(child, mode)
  table.remove(row, 1)
  if child.state == "completed" then
    row.right = nil
  end
  return row
end

local function child_details(child, mode)
  if child.kind == "tool" then
    return tool_view.details(child, mode)
  elseif mode == "compact" then
    return {}
  end
  return rows.text(mode == "protocol" and child.text or report(child), { markdown = true })
end

---@param group table the node
---@param nodes table<string, table>
---@param agents table<string, phenix.Agent> by session
---@param modes table<string, phenix.ViewMode> by node
---@return phenix.Row[]
function M.rows(group, nodes, agents, modes, width)
  local known, names, messages = {}, {}, 0
  for id, agent in pairs(agents) do
    if agent.name then
      known[agent.name] = { session = id, agent = agent }
    end
  end
  local seen = {}
  for _, id in ipairs(group.children) do
    local child = nodes[id]
    local name = name_of(child)
    if name and not seen[name] then
      seen[name] = true
      names[#names + 1] = name
      if child.kind == "message" and known[name] == nil then
        known[name] = { session = child.origin.session_id }
      end
    end
    if child.kind == "message" or child.name == "agent-start" or child.name == "agent-message" then
      messages = messages + 1
    end
  end

  local open = (modes[group.id] or "compact") ~= "compact"
  local title = #names > 0 and ("%d %s"):format(#names, #names == 1 and "subagent" or "subagents") or "Subagents"
  local head = { { open and " ▾ " or " ▸ ", "PhenixToolMarker" }, { title, "PhenixAgentTitle" }, fill = "PhenixAgents" }
  if messages > 0 then
    head.right = { { ("%d %s"):format(messages, messages == 1 and "message" or "messages"), "Comment" } }
  end
  if not open then
    for _, name in ipairs(names) do
      local mark, words = state_of((known[name] or {}).agent)
      vim.list_extend(head, { { "   " }, mark, { " " .. name, "PhenixAgentName" } })
      if words ~= "idle" and words ~= "closed" then
        head[#head + 1] = { " " .. words, mark[2] }
      end
    end
    return { rows.fit(head, width) }
  end

  local result = { rows.fit(head, width) }
  for _, name in ipairs(names) do
    local entry = known[name] or {}
    local mark, words = state_of(entry.agent)
    result[#result + 1] = rows.fit({ { "   " }, mark, { " " .. name, "PhenixAgentName" }, { "  " .. words, mark[2] },
      { entry.agent and entry.agent.model and "  " .. entry.agent.model or "", "Comment" },
      right = entry.session and { { "Enter opens it", "Comment" } } or nil,
      fill = "PhenixAgents", session = entry.session }, width)
  end
  for _, id in ipairs(group.children) do
    local child, mode = nodes[id], modes[id] or "compact"
    local row = child_row(child, mode)
    table.insert(row, 1, { "   " })
    row.fill = "PhenixAgentsBody"
    local shown = vim.list_extend({ rows.fit(row, width) }, tool_view.below(child_details(child, mode), "PhenixAgentsText"))
    for _, part in ipairs(shown) do
      part.node = id
      result[#result + 1] = part
    end
  end
  return result
end

return M
