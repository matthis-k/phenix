-- The work with agents after a prompt: one line that counts them. Opened, it is
-- a group chat with a line for each message, and each of those opens, too.
local rows = require("phenix_nvim.transcript.rows")
local theme = require("phenix_nvim.transcript.theme")
local tool_view = require("phenix_nvim.transcript.tool_view")

local M = {}

---@param agent phenix.Agent
---@return phenix.Chunk mark
---@return string words
local function state_of(agent)
  local state = agent.state
  if state == nil or state == "stored" or state == "stopped" then
    return { "○", "Comment" }, "closed"
  end
  if agent.asking then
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
  return { "●", "DiagnosticOk" }, "done"
end

-- The host puts a line before the report. The name says the same.
local function report(node)
  return (node.text:gsub("^Report from agent [^\n:]+:%s*\n\n", ""))
end

-- One message, or one call that is about agents.
---@param mode phenix.ViewMode
---@return phenix.Row[]
local function line(node, mode, width)
  local head, details
  if node.kind == "tool" then
    head, details = tool_view.header(node, mode), tool_view.details(node, mode)
    if node.state == "completed" then
      head.right = nil
    end
  else
    local text = node.kind == "report" and report(node) or node.text
    head = { { mode == "compact" and " ▸ " or " ▾ ", "PhenixToolMarker" },
      node.kind == "report" and { node.agent, "PhenixAgentName" } or { "Assistant", "PhenixAssistantName" },
      { mode == "compact" and "  " .. rows.preview(text) or "" } }
    details = mode == "compact" and {}
      or rows.text(mode == "protocol" and node.text or text, { markdown = true })
  end
  for _, chunk in ipairs(head) do
    if chunk[2] == "PhenixAgentName" then
      chunk[2] = theme.agent(node.number)
    end
  end
  if mode ~= "compact" and node.agent and head.right == nil then
    head.right = { { "gd opens the chat", "Comment" } }
  end
  table.insert(head, 1, { "  " })
  head.fill = "PhenixAgentsBody"
  local result = vim.list_extend({ rows.fit(head, width) }, tool_view.below(details, "PhenixAgentsText"))
  for _, row in ipairs(result) do
    row.node = node.id
  end
  return result
end

---@param group table the node
---@param projection table that it is part of
---@param agents table<string, phenix.Agent> by session
---@param modes table<string, phenix.ViewMode> by node
---@return phenix.Row[]
function M.rows(group, projection, agents, modes, width)
  width = math.max(20, width or 80)
  local by_name, names, seen = {}, {}, {}
  for _, agent in pairs(agents) do
    if agent.name then
      by_name[agent.name] = agent
    end
  end
  for _, id in ipairs(group.children) do
    local child = projection.nodes[id]
    -- A start that failed made no agent.
    if child.agent and not seen[child.agent] and not (child.name == "agent-start" and child.state == "failed") then
      seen[child.agent] = true
      names[#names + 1] = child.agent
    end
  end

  -- What an agent does now belongs to the last prompt that it works for.
  local count, states = { asks = 0, blocked = 0, failed = 0, running = 0, done = 0 }, {}
  for _, name in ipairs(names) do
    local agent = by_name[name] or {}
    if agent.state ~= nil and projection.latest[name] ~= group.id then
      agent = { state = "idle", model = agent.model }
    end
    local mark, words = state_of(agent)
    states[#states + 1] = { name = name, mark = mark, words = words, model = agent.model }
    local kind = agent.asking and "asks" or (words == "blocked" or words == "failed") and words
      or (words == "done" or words == "closed") and "done" or "running"
    count[kind] = count[kind] + 1
  end

  local open = (modes[group.id] or "compact") ~= "compact"
  local head = { { open and " ▾ " or " ▸ ", "PhenixToolMarker" }, { "Subagents  ", "PhenixAgentTitle" },
    fill = "PhenixAgents" }
  for _, part in ipairs({
    { count.asks, count.asks == 1 and "waits for you" or "wait for you", "DiagnosticInfo" },
    { count.blocked, "blocked", "DiagnosticError" }, { count.failed, "failed", "DiagnosticError" },
    { count.running, "running", "DiagnosticWarn" }, { count.done, "done", "DiagnosticOk" },
  }) do
    if part[1] > 0 then
      vim.list_extend(head, { { part[1] .. " " .. part[2], part[3] }, { " · ", "Comment" } })
    end
  end
  head[#head + 1] = { #names .. " total", "Comment" }
  local result = { rows.fit(head, width) }
  if not open then
    return result
  end
  for _, state in ipairs(states) do
    result[#result + 1] = rows.fit({ { "   " }, state.mark,
      { " " .. state.name, theme.agent(projection.started[state.name]) }, { "  " .. state.words, state.mark[2] },
      { state.model and "  " .. state.model or "", "Comment" },
      right = { { "Enter opens the chat", "Comment" } }, fill = "PhenixAgents", agent = state.name }, width)
  end
  for _, id in ipairs(group.children) do
    vim.list_extend(result, line(projection.nodes[id], modes[id] or "compact", width))
  end
  return result
end

return M
