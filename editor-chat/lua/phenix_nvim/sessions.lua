local colors = require("phenix_nvim.ui.colors")
local runtime = require("phenix_nvim.runtime")
local session_title = require("phenix_nvim.session_title")
local util = require("phenix_nvim.util")

local M = {}
local generation = 0
local connection_state = runtime.status().connection

runtime.on_event(function(kind, status)
  if kind ~= "status" then
    return
  end
  local next_state = status.connection
  if connection_state == "ready" and next_state ~= "ready" then
    generation = generation + 1
  end
  connection_state = next_state
end)

function M.new(callback)
  runtime.new_session(callback)
end

function M.resume(session_id, callback)
  runtime.resume_session(session_id, callback)
end

-- Workers follow their orchestrator, wherever the runtime listed them.
local function nested(items)
  local children, roots, listed = {}, {}, {}
  for _, item in ipairs(items) do
    listed[item.session_id or item.id or ""] = true
  end
  for _, item in ipairs(items) do
    local parent = (item.agent or {}).parent
    if parent ~= nil and listed[parent] then
      children[parent] = children[parent] or {}
      table.insert(children[parent], item)
    else
      roots[#roots + 1] = item
    end
  end
  local result, seen = {}, {}
  local function add(item, depth)
    if seen[item] then return end
    seen[item] = true
    result[#result + 1] = { item = item, depth = depth }
    for _, child in ipairs(children[item.session_id or item.id] or {}) do
      add(child, depth + 1)
    end
  end
  for _, item in ipairs(roots) do add(item, 0) end
  return result
end

local function agent_of(item)
  return item.agent or runtime.agent ~= nil and runtime.agent(item.session_id or item.id) or {}
end

-- The title, set in below the session that started it.
local function label(entry)
  local title = session_title.title(entry.item.session_id or entry.item.id)
  return (entry.depth > 0 and ("  "):rep(entry.depth - 1) .. "└ " or "") .. title
end

local STATES = { running = "DiagnosticWarn", blocked = "DiagnosticError" }

-- What is special about a session. Most are only stored.
local function cells(entry)
  local agent = agent_of(entry.item)
  local state = agent.state ~= "idle" and agent.state ~= "stored" and agent.state or nil
  return { { { state or "", STATES[state] } }, { { agent.model or "", colors.MUTED } } }
end

---@param callback? fun(session_id?: string, error?: table)
---@param keep? fun(item: table): boolean which sessions to offer
function M.choose(callback, keep)
  generation = generation + 1
  local picker_generation = generation
  runtime.list_sessions(function(result, error)
    if picker_generation ~= generation then
      return
    end
    if error ~= nil then
      if callback ~= nil then
        util.safe_call(callback, nil, error)
      else
        util.notify(error.message or vim.inspect(error), vim.log.levels.ERROR)
      end
      return
    end
    local source = result and (result.sessions or result) or {}
    local sessions = {}
    for _, item in ipairs(source) do
      if keep == nil or keep(item) then sessions[#sessions + 1] = item end
    end
    if result and result.partial and keep == nil then
      local seen = {}
      for _, item in ipairs(sessions) do seen[item.session_id or item.id] = true end
      for _, session_id in ipairs(session_title.ids()) do
        if not seen[session_id] then
          sessions[#sessions + 1] = { session_id = session_id }
          seen[session_id] = true
        end
      end
    end
    if #sessions == 0 then
      if callback ~= nil then
        util.safe_call(callback, nil, nil)
      else
        util.notify("No saved Phenix sessions", vim.log.levels.INFO)
      end
      return
    end
    local choices = {}
    for _, entry in ipairs(nested(sessions)) do
      local session_id = entry.item.session_id or entry.item.id
      if type(session_id) == "string" and session_id ~= "" then
        entry.session_id = session_id
        choices[#choices + 1] = entry
      end
    end
    local active = runtime.status().session_id
    vim.ui.select(choices, {
      prompt = "Phenix sessions",
      format_item = function(entry)
        local parts = { label(entry) }
        for _, cell in ipairs(cells(entry)) do
          if cell[1][1] ~= "" then parts[#parts + 1] = cell[1][1] end
        end
        return table.concat(parts, "  ·  ")
      end,
      phenix = {
        label = label, cells = cells,
        current = function(entry) return entry.session_id == active end,
      },
    }, function(entry)
      if picker_generation ~= generation then
        return
      end
      if entry == nil then
        util.safe_call(callback, nil, nil)
        return
      end
      local session_id = entry.session_id
      -- An open session is up to date and may be answering: only show it.
      local open = runtime.is_open ~= nil and runtime.is_open(session_id)
      local load = open and runtime.activate_session or runtime.resume_session
      load(session_id, function(_, resume_error)
        if picker_generation ~= generation then
          return
        end
        if callback ~= nil then
          util.safe_call(callback, resume_error == nil and session_id or nil, resume_error)
        elseif resume_error ~= nil then
          util.notify(resume_error.message or vim.inspect(resume_error), vim.log.levels.ERROR)
        end
      end)
    end)
  end)
end

return M
