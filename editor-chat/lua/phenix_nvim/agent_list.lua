-- The agents of an orchestrator: what each does, for how long and what it changed.
local agents = require("phenix_nvim.agents")
local rows = require("phenix_nvim.ui.rows")
local runtime = require("phenix_nvim.runtime")
local theme = require("phenix_nvim.transcript.theme")
local view = require("phenix_nvim.ui.view")
local waiting = require("phenix_nvim.waiting")

local M = {}

local function plural(count, word)
  return count > 0 and ("%d %s%s"):format(count, word, count == 1 and "" or "s") or ""
end

local function tokens(count)
  count = count or 0
  if count < 1000 then return count > 0 and count .. " tokens" or "" end
  return count < 1e6 and ("%dk tokens"):format(count / 1000 + 0.5) or ("%.1fM tokens"):format(count / 1e6)
end

-- How long its turn takes, or took.
local function duration(worker)
  local step = runtime.step(worker.id)
  if not step or not step.began or not step.last then return "" end
  local ended = worker.kind == "running" or worker.kind == "asks"
  local seconds = math.max(0, math.floor(((ended and os.time() * 1000 or step.last) - step.began) / 1000))
  if seconds < 60 then return seconds .. "s" end
  return seconds < 3600 and math.floor(seconds / 60) .. "m" or ("%dh %02dm"):format(seconds / 3600, seconds % 3600 / 60)
end

local function pad(text, width, left)
  local space = (" "):rep(math.max(0, width - vim.fn.strdisplaywidth(text)))
  return left and space .. text or text .. space
end

local function content(root, started, width)
  local workers = agents.workers(root)
  local entries, widths = {}, { 0, 0, 0, 0 }
  for _, worker in ipairs(workers) do
    local entry = { worker.name, plural(#agents.files(worker.id), "file"),
      tokens((runtime.agent(worker.id) or {}).tokens), duration(worker) }
    entries[#entries + 1] = entry
    for column, text in ipairs(entry) do widths[column] = math.max(widths[column], vim.fn.strdisplaywidth(text)) end
  end
  widths[1] = math.min(widths[1], 24)
  local result = {}
  for index, worker in ipairs(workers) do
    local entry, right = entries[index], {}
    for column = 2, 4 do
      if widths[column] > 0 then
        right[#right + 1] = { (#right > 0 and "   " or "") .. pad(entry[column], widths[column], true), "PhenixMuted" }
      end
    end
    local row = rows.fit({ { " " }, worker.mark, { " " },
      { pad(rows.truncate(worker.name, widths[1]), widths[1]), theme.agent(started[worker.name]) },
      { "  " .. worker.doing, worker.kind ~= "running" and worker.kind ~= "done" and worker.mark[2] or nil },
      right = #right > 0 and right or nil }, width)
    row.key, row.session = worker.id, worker.id
    result[#result + 1] = row
  end
  local shared = agents.shared_files(workers)
  if #shared > 0 then
    result[#result + 1] = { { "" } }
    for _, file in ipairs(shared) do
      local row = rows.fit({ { " ! ", "DiagnosticWarn" }, { file.path, "Directory" },
        { "  changed by " .. table.concat(file.names, ", "), "DiagnosticWarn" } }, width)
      row.key = "file:" .. file.path
      result[#result + 1] = row
    end
  end
  return result
end

---@param root string the session that started them
function M.open(root)
  local function go(self, session_id)
    self.finish(function() agents.open(session_id) end)
  end
  local function on_agent(_, row) return row ~= nil and row.session ~= nil end
  view.open({
    title = "Subagents",
    filetype = "phenix-agents",
    width = 100,
    every = 1000,
    subscribe = agents.subscribe,
    draw = function(self)
      local shown = content(root, (agents.transcript(root) or {}).started or {}, self.width())
      if #shown == 0 then shown = { { { " No subagents run for this chat.", "PhenixMuted" } } } end
      return { rows = shown }
    end,
    keys = {
      { "<CR>", "open", function(self, row) if row and row.session then go(self, row.session) end end,
        when = on_agent },
      { "x", "stop", function(_, row)
        if not (row and row.session) then return end
        if waiting.waits(runtime.agent(row.session)) then waiting.choose(row.session)
        else runtime.cancel(row.session) end
      end, when = on_agent },
      { "o", "orchestrator", function(self) go(self, root) end },
      { "t", "timeline", function(self)
        self.finish(function() require("phenix_nvim.timeline").open(root) end)
      end },
    },
  })
end

return M
