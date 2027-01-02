-- Everything that an orchestrator and its agents said and did, in the order of
-- time, one line each.
local agents = require("phenix_nvim.agents")
local rows = require("phenix_nvim.ui.rows")
local runtime = require("phenix_nvim.runtime")
local theme = require("phenix_nvim.transcript.theme")
local tool_view = require("phenix_nvim.transcript.tool_view")
local view = require("phenix_nvim.ui.view")

local M = {}

---@class phenix.TimelineEntry
---@field node table of the transcript
---@field session string whose transcript it is from
---@field time integer 0 if nobody recorded it
---@field from string
---@field to? string
---@field text? string

local ROOT = "orchestrator"

-- The same words stand in the transcripts of both sides. The call of the
-- orchestrator and the answer of the agent are the originals.
local function originals(sessions)
  local sent, answers = {}, {}
  for _, session in ipairs(sessions) do
    for _, id in ipairs(session.transcript.order) do
      local node = session.transcript.nodes[id]
      if node.kind == "tool" and node.agent and type(node.input) == "table" and node.state ~= "failed" then
        sent[node.agent .. "\0" .. tostring(node.input.task or node.input.text)] = true
      elseif node.kind == "message" and node.role == "assistant" then
        answers[session.name .. "\0" .. vim.trim(node.text)] = true
      end
    end
  end
  return sent, answers
end

---@param sessions { id: string, name: string, transcript: table }[] the orchestrator first
---@return phenix.TimelineEntry[]
function M.entries(sessions)
  local root = sessions[1]
  local sent, answers = originals(sessions)
  local result = {}
  for number, session in ipairs(sessions) do
    local time = 0
    for index, id in ipairs(session.transcript.order) do
      local node = session.transcript.nodes[id]
      -- What has no time of its own stays behind what came before it.
      time = math.max(time, node.time or 0)
      local entry = { node = node, session = session.id, time = time, from = session.name, order = { number, index } }
      if node.kind == "message" and node.role == "user" then
        entry.from, entry.to = node.origin and (node.origin.session_id == root.id and ROOT or node.origin.name) or "You",
          number > 1 and session.name or nil
        entry.text = node.text
        if entry.from == ROOT and sent[session.name .. "\0" .. node.text] then entry = nil end
      elseif node.kind == "report" then
        entry.from, entry.text = node.agent, node.text:gsub("^Report from agent [^\n:]+:%s*\n\n", "")
        if answers[node.agent .. "\0" .. vim.trim(entry.text)] then entry = nil end
      elseif node.kind == "message" then
        entry.text = node.text
      elseif node.kind == "diagnostic" then
        entry.text = node.message
      elseif node.kind ~= "tool" then
        entry = nil
      end
      result[#result + 1] = entry
    end
  end
  table.sort(result, function(left, right)
    if left.time ~= right.time then return left.time < right.time end
    if left.order[1] ~= right.order[1] then return left.order[1] < right.order[1] end
    return left.order[2] < right.order[2]
  end)
  return result
end

local function name_color(name, started)
  return name == "You" and "PhenixUserName" or name == ROOT and "PhenixAssistantName" or theme.agent(started[name])
end

local function row_of(entry, open, name_width, started, width)
  local node = entry.node
  local mode = open and "human" or "compact"
  local clock = entry.time > 0 and os.date("%H:%M:%S", math.floor(entry.time / 1000)) or "   –    "
  local name = rows.truncate(entry.from, name_width)
  local row = { { " " .. clock .. " ", "PhenixMuted" }, { name, name_color(entry.from, started) },
    { (" "):rep(name_width - vim.fn.strdisplaywidth(name)) } }
  local details = {}
  if node.kind == "tool" then
    local header = tool_view.header(node, mode)
    for _, chunk in ipairs(header) do
      row[#row + 1] = { chunk[1], chunk[2] == "PhenixAgentName" and theme.agent(started[node.agent]) or chunk[2] }
    end
    row.right, row.fill = header.right, header.fill
    details = tool_view.below(tool_view.details(node, mode), "PhenixToolBody")
  else
    row[#row + 1] = { open and " ▾ " or " ▸ ", "PhenixToolMarker" }
    if entry.to then
      vim.list_extend(row, { { "→ ", "PhenixMuted" }, { entry.to .. "  ", name_color(entry.to, started) } })
    end
    row[#row + 1] = { open and "" or rows.preview(entry.text), node.kind == "diagnostic" and "DiagnosticWarn" or nil }
    if entry.from == "You" then row.fill = "PhenixUserMessage" end
    details = open and tool_view.below(rows.text(entry.text), "PhenixAgentsText") or {}
  end
  local result = vim.list_extend({ rows.fit(row, width) }, details)
  for index, shown in ipairs(result) do
    shown.entry, shown.key = entry, entry.session .. node.id .. (index > 1 and ":" .. index or "")
  end
  return result
end

---@param root string the session that started the others
function M.open(root)
  local opened, only, problems = {}, nil, {}

  local function sessions()
    local result = { { id = root, name = ROOT, transcript = agents.transcript(root) } }
    if result[1].transcript == nil then return {} end
    for _, worker in ipairs(agents.workers(root)) do
      result[#result + 1] = { id = worker.id, name = worker.name, transcript = agents.transcript(worker.id) }
    end
    -- One that is still loading has no transcript.
    return vim.tbl_filter(function(session) return session.transcript ~= nil end, result)
  end

  local function draw(self)
    local all, width = sessions(), self.width()
    if #all == 0 then return { rows = { { { " This chat is empty.", "PhenixMuted" }, key = "" } } } end
    local started, name_width = all[1].transcript.started, #ROOT
    for _, session in ipairs(all) do
      name_width = math.max(name_width, vim.fn.strdisplaywidth(session.name))
    end
    name_width = math.min(name_width, 20)
    local result, day, untimed = {}, nil, false
    for _, entry in ipairs(M.entries(all)) do
      if only == nil or entry.from == only or entry.to == only or entry.node.agent == only then
        local date = entry.time > 0 and os.date("%Y-%m-%d", math.floor(entry.time / 1000)) or nil
        if day and date and date ~= day then
          result[#result + 1] = { { " " .. date, "Title" }, key = date }
        end
        day, untimed = date or day, untimed or date == nil
        vim.list_extend(result, row_of(entry, opened[entry.session .. entry.node.id], name_width, started, width))
      end
    end
    local bar = { only and "only " .. only or "everyone" }
    if untimed then bar[#bar + 1] = "older turns have no time, so they stand first, one agent after the other" end
    for name, problem in pairs(problems) do bar[#bar + 1] = name .. " is missing: " .. problem end
    return { rows = result, bar = { { table.concat(bar, " · "), "PhenixMuted" } } }
  end

  local shown = view.open({
    title = "Timeline",
    filetype = "phenix-timeline",
    reading = true,
    tail = true,
    height = math.huge,
    width = math.huge,
    subscribe = agents.subscribe,
    draw = draw,
    keys = {
      { "<CR>", "whole text", function(self, row)
        if not row or not row.entry then return end
        local key = row.entry.session .. row.entry.node.id
        opened[key] = not opened[key] or nil
        -- The cursor goes to the line that opened, also from inside.
        self.select(key)
        self.refresh()
      end },
      { "f", "only this agent", function(self, row)
        local entry = row and row.entry
        only = only == nil and entry and (entry.node.agent or entry.to or entry.from) or nil
        self.refresh()
      end, help = "only this agent, or everyone again" },
      { "gd", "its chat", function(self, row)
        if not row or not row.entry then return end
        local session = row.entry.session
        for id, agent in pairs(runtime.workers(root)) do
          if agent.name == row.entry.node.agent then session = id end
        end
        self.finish(function() agents.open(session) end)
      end },
      { "a", "agents", function(self)
        self.finish(function() require("phenix_nvim.actions").show_agents() end)
      end },
    },
  })
  runtime.follow_workers(root, nil, function(id, problem)
    problems[(runtime.agent(id) or {}).name or id] = problem.message or "it could not be loaded"
    shown.refresh()
  end)
  return shown
end

return M
