-- A scripted ACP host with managed sessions, for tests of the chat windows.
-- Nothing is answered before the test says so.
local META = "io.github.matthis-k.phenix-ai/"
local M = { prompts = {}, loads = {}, listed = {}, cancelled = {}, closed = {} }
local process, created = nil, 0

function M.send(message)
  message.jsonrpc = "2.0"
  process.on_stdout(21, { vim.json.encode(message), "" })
end

local handlers = {
  initialize = function(_, params)
    assert(params.clientCapabilities._meta[META .. "managedSessions"] == true)
    return { protocolVersion = 1, agentCapabilities = {
      loadSession = true, sessionCapabilities = { list = vim.empty_dict(), close = vim.empty_dict() },
      promptCapabilities = { image = true }, _meta = { [META .. "managedSessions"] = true },
    } }
  end,
  ["session/new"] = function()
    created = created + 1
    return { sessionId = "s-" .. created }
  end,
  ["session/list"] = function(_, params)
    local sessions = {}
    for _, item in ipairs(M.listed) do
      sessions[#sessions + 1] = { sessionId = item.id, cwd = params.cwd, title = item.id,
        _meta = item.agent and { [META .. "agent"] = item.agent } or nil }
    end
    return { sessions = sessions }
  end,
  ["session/load"] = function(id, params)
    M.loads[#M.loads + 1] = { id = id, session = params.sessionId }
  end,
  ["session/close"] = function(_, params)
    M.closed[#M.closed + 1] = params.sessionId
    return vim.empty_dict()
  end,
  ["session/prompt"] = function(id, params)
    M.prompts[#M.prompts + 1] = { id = id, session = params.sessionId, prompt = params.prompt }
  end,
}

vim.fn.jobstart = function(_, options) process = options; return 21 end
vim.fn.jobstop = function() return 1 end
vim.fn.chansend = function(_, raw)
  local message = vim.json.decode(raw)
  if message.method == "session/cancel" then
    M.cancelled[#M.cancelled + 1] = message.params.sessionId
  end
  local result = handlers[message.method] and handlers[message.method](message.id, message.params)
  if result ~= nil then
    vim.schedule(function() M.send({ id = message.id, result = result }) end)
  end
  return #raw
end

function M.answer(id, result) M.send({ id = id, result = result or vim.empty_dict() }) end
function M.fail(id, message)
  M.send({ id = id, error = { code = -32603, message = "Internal error", data = {
    format = "phenix.basic.error.v1", code = "ModelFailed", message = message } } })
end

---@param options? { replay?: boolean, origin?: table }
function M.update(session, kind, content, options)
  options = options or {}
  if type(content) == "string" then content = { type = "text", text = content } end
  M.send({ method = "session/update", params = { sessionId = session,
    update = { sessionUpdate = kind, content = content,
      _meta = options.origin and { [META .. "origin"] = options.origin } or nil },
    _meta = options.replay and { [META .. "replay"] = true } or nil } })
end

function M.changed(session, state, agent)
  M.send({ method = "_phenix/session/changed", params = vim.tbl_extend("force", {
    sessionId = session, parent = vim.NIL, name = vim.NIL, model = "demo", queued = 0, state = state,
  }, agent or {}) })
end

---Take a prompt up and stream its answer; the turn stays open.
function M.start(index, answer)
  local item = M.prompts[index]
  M.changed(item.session, "running")
  for _, block in ipairs(item.prompt) do
    M.update(item.session, "user_message_chunk", block)
  end
  if answer then M.update(item.session, "agent_message_chunk", answer) end
end

function M.finish(index)
  M.changed(M.prompts[index].session, "idle")
  M.answer(M.prompts[index].id, { stopReason = "end_turn" })
end

-- Helpers for the windows.
function M.eventually(check, message)
  assert(vim.wait(1000, check, 5), message or debug.traceback("nothing happened"))
end
function M.surface() return require("phenix_nvim.sidebar").current_surface() end
function M.lines(win)
  return vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(win), 0, -1, false)
end
function M.transcript() return table.concat(M.lines(M.surface().transcript_win), "\n") end
function M.shows(text)
  M.eventually(function() return M.transcript():find(text, 1, true) ~= nil end,
    vim.inspect(text) .. " is not in " .. M.transcript())
end
function M.bar(role)
  local win = M.surface()[role .. "_win"]
  local config = vim.api.nvim_win_get_config(win)
  local rows = vim.tbl_map(function(part) return part[1] end, config.title or {})
  -- The first letter is the border before the title.
  if config.title then table.insert(rows, 1, config.border[2][1]) end
  return table.concat(rows) .. "\n" .. vim.api.nvim_eval_statusline(vim.wo[win].winbar,
    { winid = win, use_winbar = true, maxwidth = 200 }).str
end
function M.write(text)
  vim.api.nvim_buf_set_lines(vim.api.nvim_win_get_buf(M.surface().compose_win), 0, -1, false,
    vim.split(text, "\n"))
end
function M.press(keys)
  vim.api.nvim_feedkeys(vim.keycode(keys), "mtx", false)
end
---Put the cursor of the transcript on the first line that contains the text.
function M.go_to(text)
  local win = M.surface().transcript_win
  vim.api.nvim_set_current_win(win)
  for row, line in ipairs(M.lines(win)) do
    local column = line:find(text, 1, true)
    if column ~= nil then
      vim.api.nvim_win_set_cursor(win, { row, column - 1 })
      return
    end
  end
  error(vim.inspect(text) .. " is not in the transcript")
end

vim.o.columns, vim.o.lines = 160, 50
vim.cmd("runtime plugin/phenix.lua")
require("phenix_nvim").setup({ command = "fake", width = 0.6 })
return M
