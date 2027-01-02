-- How tool calls look in the transcript. Each tool can have a view of its own;
-- the ones that come with the chat are in `views.lua` and use the same
-- `register` as any other plugin.
local rows = require("phenix_nvim.ui.rows")

local M = {}

---@class phenix.ToolCall
---@field name string
---@field environment? string where the tool runs, such as "local"
---@field state "running"|"completed"|"failed"
---@field input? any what the agent reports, often a table or a string
---@field output? any the result, or the reason why it failed
---@field output_streams? { stdout?: string, stderr?: string }
---@field open boolean whether the details stand below the summary

---@class phenix.ToolView
---@field summary? fun(call: phenix.ToolCall): phenix.Chunk[] the call in one line
---@field details? fun(call: phenix.ToolCall): phenix.Row[] what opening it shows
---@field status? fun(call: phenix.ToolCall): phenix.Chunk? if the state does not say it all

---@alias phenix.ViewMode "compact"|"human"|"protocol" closed, opened, everything as it was sent

---@type table<string, phenix.ToolView>
local views = {}
-- As wide as the marker. Markdown takes four spaces for a code block.
local INDENT = "   "
local LIMIT = 14

---Show calls of these tools with this view. A later view replaces an earlier
---one; `nil` returns to the plain one.
---@param names string|string[]
---@param view? phenix.ToolView
function M.register(names, view)
  for _, name in ipairs(type(names) == "table" and names or { names }) do
    views[name] = view
  end
end

---@return phenix.ToolCall
local function call_of(node, mode)
  return { open = mode ~= "compact", name = node.name or tostring(node.callable_id or "unknown"), environment = node.environment,
    state = node.state, input = node.input, output = node.output, output_streams = node.output_streams }
end

local function readable(value)
  if value == nil then
    return nil
  end
  return type(value) == "string" and value or vim.inspect(value)
end

---The output as text, also if the tool gave its streams apart.
---@param call phenix.ToolCall
---@return string? output
---@return string? errors
function M.output(call)
  local streams = call.output_streams or type(call.output) == "table" and call.output or {}
  local out, err = streams.stdout or streams.output or streams.text, streams.stderr
  if out == nil and err == nil then
    out = readable(call.output)
  end
  return out ~= "" and readable(out) or nil, err ~= "" and readable(err) or nil
end

---A field with its name in front, and below it if it has several lines.
---@param options? phenix.TextOptions
---@return phenix.Row[]
function M.field(name, value, options)
  local shown = rows.text(readable(value), options)
  local label = { name .. ": ", "PhenixToolLabel" }
  if #shown == 1 and not shown[1].markdown then
    table.insert(shown[1], 1, label)
  else
    table.insert(shown, 1, { label })
  end
  return shown
end

local function plain_details(call, limit)
  local result = {}
  local function add(name, value, options)
    vim.list_extend(result, M.field(name, value, vim.tbl_extend("force", { limit = limit }, options or {})))
  end
  if type(call.input) == "table" and not vim.islist(call.input) then
    local names = vim.tbl_keys(call.input)
    table.sort(names, function(left, right) return tostring(left) < tostring(right) end)
    for _, name in ipairs(names) do
      add(tostring(name), call.input[name])
    end
  elseif call.input ~= nil then
    add("input", call.input)
  else
    result[1] = { { "input: ", "PhenixToolLabel" }, { "the agent did not send it", "PhenixMuted" } }
  end
  local out, err = M.output(call)
  if out ~= nil then
    local failed = call.state == "failed"
    add(failed and "error" or "output", out, { group = failed and "DiagnosticError" or nil })
  end
  if err ~= nil then
    add("stderr", err, { group = "DiagnosticWarn" })
  end
  return result
end

---@type phenix.ToolView
local plain = {
  summary = function(call)
    local input = call.input
    if type(input) == "table" then
      local key = next(input)
      input = key ~= nil and next(input, key) == nil and input[key] or nil
    end
    return { { call.name, "PhenixToolName" },
      { input ~= nil and "  " .. rows.first_line(readable(input)) or "", "PhenixMuted" } }
  end,
  details = function(call) return plain_details(call, LIMIT) end,
}

-- A view is code of a plugin. If it fails, the call shows as without it.
local function ask(part, call)
  local view = views[call.name]
  if view == nil or view[part] == nil then
    return plain[part] and plain[part](call) or nil
  end
  local ok, result = pcall(view[part], call)
  if ok and (type(result) == "table" or part == "status" and result == nil) then
    return result
  end
  local shown = plain[part] and plain[part](call) or nil
  if part == "details" then
    table.insert(shown, { { "The view of this tool failed: " .. rows.first_line(result), "DiagnosticWarn" } })
  end
  return shown
end

---@return phenix.Chunk
function M.status(state)
  if state == "completed" then
    return { "✓", "PhenixToolCompleted" }
  elseif state == "failed" then
    return { "✗ failed", "PhenixToolFailed" }
  end
  return { "◌ running", "PhenixToolRunning" }
end

---The call in a few words, without colors.
---@param call phenix.ToolCall
function M.summary(call)
  return vim.trim(rows.line(ask("summary", call)))
end

---The one line that every call has.
---@param mode phenix.ViewMode
---@return phenix.Row
function M.header(node, mode)
  local call = call_of(node, mode)
  local row = { { mode == "compact" and " ▸ " or " ▾ ", "PhenixToolMarker" },
    fill = "PhenixTool", right = { ask("status", call) or M.status(call.state) } }
  return vim.list_extend(row, ask("summary", call))
end

---What stands below that line.
---@param mode phenix.ViewMode
---@return phenix.Row[]
function M.details(node, mode)
  local call = call_of(node, mode)
  if mode == "compact" then
    return {}
  elseif mode == "human" then
    return ask("details", call)
  end
  local where = call.environment and ("  in " .. call.environment) or ""
  local result = { { { "tool: ", "PhenixToolLabel" }, { call.name }, { where, "PhenixMuted" } } }
  return vim.list_extend(result, plain_details(call))
end

---@param mode? phenix.ViewMode
---@param width? integer
---@return phenix.Row[]
function M.rows(node, mode, width)
  mode, width = mode or "compact", math.max(20, width or 80)
  local result = { rows.fit(M.header(node, mode), width) }
  return vim.list_extend(result, M.below(M.details(node, mode), "PhenixToolBody"))
end

---Rows below a line that opened, with a bar at their left.
---@param body phenix.Row[]
---@param fill string for rows without their own
---@return phenix.Row[]
function M.below(body, fill)
  return vim.tbl_map(function(row)
    local result = vim.tbl_extend("force", {}, row, { fill = row.fill or fill, bar = true })
    -- One row is one line of the buffer, whatever a view returned.
    for index, chunk in ipairs(row) do
      result[index] = { rows.clean(chunk[1]):gsub("\n", " "), chunk[2] }
    end
    table.insert(result, 1, { INDENT })
    return result
  end, body)
end

return M
