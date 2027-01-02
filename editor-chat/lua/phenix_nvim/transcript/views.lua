-- Views for the tools that are common. Another plugin replaces one of them with
-- `require("phenix_nvim").tool_view(name, view)`.
local rows = require("phenix_nvim.ui.rows")
local tool_view = require("phenix_nvim.transcript.tool_view")

local OUTPUT = 14
local FILE = 14
local CHANGE = 60

-- Some agents put the arguments one level deeper.
local function input_of(call)
  local input = call.input
  if type(input) == "table" and type(input.arguments) == "table" then
    return input.arguments
  end
  return input
end

-- The argument, if there is one, or the first of these fields.
local function argument(call, ...)
  local input = input_of(call)
  if type(input) == "table" then
    for _, name in ipairs({ ... }) do
      if type(input[name]) == "string" then
        return input[name]
      end
    end
    return ""
  end
  return input ~= nil and tostring(input) or ""
end

local function named(verb, subject, more)
  return { { verb .. " ", "PhenixToolName" }, { rows.first_line(subject), "PhenixToolSubject" },
    { more and "  " .. more or "", "PhenixMuted" } }
end

-- What a tool answered, or that there is nothing yet.
local function answer(call, options)
  local out, err = tool_view.output(call)
  options = vim.tbl_extend("keep", options or {}, { limit = OUTPUT })
  if call.state == "failed" then
    options.group, options.fill = "DiagnosticError", "PhenixFailure"
  end
  local result = out and rows.text(out, options) or {}
  if err then
    vim.list_extend(result, rows.text(err, { limit = OUTPUT, group = "DiagnosticWarn" }))
  end
  if #result == 0 then
    result[1] = { { call.state == "running" and "running…" or "no output", "PhenixMuted" } }
  end
  return result
end

local function plural(count, word)
  return ("%d %s%s"):format(count, word, count == 1 and "" or "s")
end

local function line_count(text)
  return select(2, text:gsub("\n", "")) + ((text == "" or text:sub(-1) == "\n") and 0 or 1)
end

-- `run-command` answers with one text for the exit code and both streams.
local function finished_command(call)
  if type(call.output) ~= "string" then
    return nil
  end
  local exit, out, err = call.output:match("^exit: ([^\n]*)\nstdout:\n(.*)\nstderr:\n(.*)$")
  return exit and { exit = exit, call = vim.tbl_extend("force", call,
    { output_streams = { stdout = out, stderr = err } }) } or nil
end

tool_view.register({ "run-command", "bash", "workspace.shell" }, {
  summary = function(call)
    return { { "$ ", "PhenixToolLabel" }, { rows.first_line(argument(call, "command", "name")), "PhenixToolName" } }
  end,
  -- The call worked, but the command may not have.
  status = function(call)
    local done = finished_command(call)
    if done and done.exit ~= "exit status: 0" then
      return { "✗ " .. done.exit:gsub("exit status: ", "exit "), "PhenixToolFailed" }
    end
  end,
  details = function(call)
    local command = argument(call, "command", "name")
    local result = {}
    if command:find("\n", 1, true) then
      result = rows.text(command, { group = "PhenixToolSubject" })
    end
    local done = finished_command(call)
    return vim.list_extend(result, answer(done and done.call or call))
  end,
})

tool_view.register("run-check", {
  summary = function(call) return named("Check", argument(call, "name")) end,
  status = function(call)
    if type(call.output) == "string" and call.output:find("^Check %S+ failed") then
      return { "✗ failed", "PhenixToolFailed" }
    end
  end,
  details = answer,
})

tool_view.register({ "workspace-read", "read-text", "workspace.read" }, {
  summary = function(call)
    local lines = call.state == "completed" and type(call.output) == "string"
      and plural(line_count(call.output), "line") or nil
    return named("Read", argument(call, "path", "resource", "uri"), lines)
  end,
  details = function(call) return answer(call, { limit = FILE }) end,
})

tool_view.register("workspace-list", {
  summary = function(call) return named("List", argument(call, "path")) end,
  details = answer,
})

tool_view.register("workspace-remove", {
  summary = function(call) return named("Delete", argument(call, "path")) end,
  details = answer,
})

---@return phenix.Row[] rows
---@return integer added
---@return integer removed
local function change(old, new)
  local diff = (vim.text and vim.text.diff or vim.diff)(old, new, { ctxlen = 2 })
  local result, added, removed = {}, 0, 0
  for line in tostring(diff):gmatch("[^\n]+") do
    local first = line:sub(1, 1)
    if first == "+" then
      added = added + 1
      result[#result + 1] = { { line }, fill = "PhenixAdded" }
    elseif first == "-" then
      removed = removed + 1
      result[#result + 1] = { { line }, fill = "PhenixRemoved" }
    elseif first == " " then
      result[#result + 1] = { { line } }
    end
  end
  if #result > CHANGE + 1 then
    local left = #result - CHANGE
    result = vim.list_slice(result, 1, CHANGE)
    result[#result + 1] = { { ("… %d more lines, 3 shows all"):format(left), "PhenixMuted" } }
  end
  return result, added, removed
end

-- An edit replaces `old` by `new`; a new file has only its `text`.
local function change_of(call)
  local input = input_of(call)
  if type(input) ~= "table" then
    return {}, 0, 0
  end
  local function ended(text)
    text = type(text) == "string" and text or ""
    return (text == "" or text:sub(-1) == "\n") and text or text .. "\n"
  end
  return change(ended(input.old), ended(input.new or input.text))
end

local function change_view(verb)
  return {
    summary = function(call)
      local _, added, removed = change_of(call)
      local result = named(verb, argument(call, "path"))
      result[3] = { added > 0 and "  +" .. added or "", "PhenixToolCompleted" }
      result[4] = { removed > 0 and "  −" .. removed or "", "PhenixToolFailed" }
      return result
    end,
    details = function(call)
      local result = change_of(call)
      return call.state == "failed" and vim.list_extend(result, answer(call)) or result
    end,
  }
end

tool_view.register("workspace-edit", change_view("Edit"))
tool_view.register("workspace-create", change_view("Create"))

tool_view.register("memory.record", {
  summary = function(call) return named("Remember", argument(call, "content")) end,
})

-- Agents. The name comes first, then the text, as long as it is not below.
local function to_agent(sign, call, text)
  return { { sign .. " ", "PhenixAgentMark" }, { argument(call, "name"), "PhenixAgentName" },
    { call.open and "" or "  " .. rows.preview(text) } }
end

local function with_text(field)
  return function(call)
    local result = rows.text(argument(call, field), { markdown = true })
    return call.state == "failed" and vim.list_extend(result, answer(call)) or result
  end
end

tool_view.register("agent-start", {
  summary = function(call) return to_agent("+", call, argument(call, "task")) end,
  details = with_text("task"),
})

tool_view.register("agent-message", {
  summary = function(call) return to_agent("→", call, argument(call, "text")) end,
  details = with_text("text"),
})

tool_view.register("agent-stop", {
  summary = function(call) return to_agent("■", call, "stopped") end,
  details = answer,
})

tool_view.register("agent-list", {
  summary = function() return { { "· looked at its agents", "PhenixMuted" } } end,
})

tool_view.register("agent-models", {
  summary = function(call)
    local search = argument(call, "search")
    return { { "· looked for models" .. (search ~= "" and ": " .. rows.first_line(search) or ""), "PhenixMuted" } }
  end,
})
