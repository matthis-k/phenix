-- The agents of a session as participants of its chat: each message to or from
-- one is a line that opens, and a status says who works.
local rows = require("phenix_nvim.transcript.rows")
local theme = require("phenix_nvim.transcript.theme")
local tool_view = require("phenix_nvim.transcript.tool_view")

local M = {}

---@param agent phenix.Agent
---@return phenix.Chunk mark
---@return string? words
local function state_of(agent)
  local state = agent.state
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
  return { "●", "DiagnosticOk" }
end

---What the agents do, as long as one of them is not done.
---@param agents table<string, phenix.Agent> by session
---@param numbers table<string, integer> of the names, for their colors
---@return phenix.Row?
function M.status(agents, numbers, width)
  local open, active = {}, false
  for _, agent in pairs(agents) do
    if agent.name and agent.state and agent.state ~= "stored" and agent.state ~= "stopped" then
      open[#open + 1] = agent
      active = active or agent.state ~= "idle" or agent.asking
    end
  end
  if not active then
    return nil
  end
  table.sort(open, function(left, right)
    local first, second = numbers[left.name] or math.huge, numbers[right.name] or math.huge
    return first < second or first == second and left.name < right.name
  end)
  local row = { { (" %d %s"):format(#open, #open == 1 and "subagent" or "subagents"), "PhenixAgentTitle" } }
  for _, agent in ipairs(open) do
    local mark, words = state_of(agent)
    vim.list_extend(row, { { "   " }, mark, { " " .. agent.name, theme.agent(numbers[agent.name]) },
      { words and " " .. words or "", mark[2] } })
  end
  return rows.fit(row, width)
end

-- The host puts a line before the report. The name says the same.
local function report(node)
  return (node.text:gsub("^Report from agent [^\n:]+:%s*\n\n", ""))
end

---The message of an agent, or a call that is about one.
---@param mode? phenix.ViewMode
---@return phenix.Row[]
function M.rows(node, mode, width)
  mode, width = mode or "compact", math.max(20, width or 80)
  local head, details
  if node.kind == "report" then
    head = { { mode == "compact" and " ▸ " or " ▾ ", "PhenixToolMarker" }, { node.agent, "PhenixAgentName" },
      { mode == "compact" and "  " .. rows.preview(report(node)) or "" } }
    details = mode == "compact" and {}
      or rows.text(mode == "protocol" and node.text or report(node), { markdown = true })
  else
    head, details = tool_view.header(node, mode), tool_view.details(node, mode)
    if node.state == "completed" then
      head.right = nil
    end
  end
  for _, chunk in ipairs(head) do
    if chunk[2] == "PhenixAgentName" then
      chunk[2] = theme.agent(node.number)
    end
  end
  if mode ~= "compact" and head.right == nil then
    head.right = { { "gd opens the chat", "Comment" } }
  end
  head.fill = "PhenixAgents"
  return vim.list_extend({ rows.fit(head, width) }, tool_view.below(details, "PhenixAgentsBody"))
end

return M
