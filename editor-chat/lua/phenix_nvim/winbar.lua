local runtime = require("phenix_nvim.runtime")
local session_title = require("phenix_nvim.session_title")
local usage = require("phenix_nvim.usage")

local M = {}
local attached = {}
local stop_listener

local function valid(win)
  return win ~= nil and vim.api.nvim_win_is_valid(win)
end

local function escape(value)
  return tostring(value or ""):gsub("%%", "%%%%")
end

local function short(value, limit)
  value = tostring(value or "")
  if vim.fn.strdisplaywidth(value) <= limit then
    return value
  end
  return vim.fn.strcharpart(value, 0, math.max(1, limit - 1)) .. "…"
end

local function segment(group, text)
  if text == nil or text == "" then
    return ""
  end
  return "%#" .. group .. "#" .. escape(text) .. "%#WinBar#"
end

local function connection(status)
  if status.connection == "failed" then
    return "DiagnosticError", "× failed"
  end
  if status.connection == "connecting" then
    return "DiagnosticWarn", "◌ connecting"
  end
  if status.connection == "ready" then
    return "DiagnosticOk", "● ready"
  end
  return "Comment", "○ " .. tostring(status.connection or "offline")
end

local function surface_is_active(surface, status)
  return surface == nil or surface.session_id == nil or surface.session_id == status.session_id
end

local function execution(status, surface)
  if not surface_is_active(surface, status) then
    return nil, nil
  end
  local value = status.execution_state
  if value == "running" or value == "pending" then
    return "DiagnosticWarn", value
  end
  if value == "failed" then
    return "DiagnosticError", "failed"
  end
  if value == "cancelled" then
    return "Comment", "cancelled"
  end
  if status.session_id ~= nil and status.settled ~= false then
    return "DiagnosticOk", "settled"
  end
  return nil, nil
end

local function surface_width(surface)
  return surface and valid(surface.transcript_win)
    and vim.api.nvim_win_get_width(surface.transcript_win) or vim.o.columns
end

local function session_label(status, surface)
  local id = status.session_id
  if surface ~= nil then
    id = surface.session_id
  end
  if id == nil then
    return nil
  end
  local limit = math.max(12, math.min(28, surface_width(surface) - 46))
  return short(session_title.title(id), limit)
end

local function model_label(status, surface)
  if not surface_is_active(surface, status) then
    return nil
  end
  local value = status.model_name or status.model_id
  if value == nil or value == "" then
    return nil
  end
  -- "ChatGPT / GPT 6.1 Sol": in a narrow window the model matters more.
  local width = surface_width(surface)
  if width < 80 then value = value:match(" / ([^/].*)$") or value end
  return short(value, width < 60 and 20 or 40)
end

local function routing_label(status, surface)
  if not surface_is_active(surface, status) then
    return nil
  end
  local value = status.routing_profile_name or status.routing_profile_id
  if value == nil or value == "" then
    return nil
  end
  return "route " .. short(value, 22)
end

local function displayed_width(value)
  value = value:gsub("%%#.-#", ""):gsub("%%%d*@.-@", ""):gsub("%%X", ""):gsub("%%%%", "%%")
  return vim.fn.strdisplaywidth(value)
end

-- The longest wording that fits, also without the `spare` cells of a less
-- useful item. The second result tells whether that item must go. Without room,
-- a limit that is close or reached still shows, and the left side is cut.
local function usage_label(status, surface, room, spare)
  if not surface_is_active(surface, status) then return nil end
  local group, texts, urgent = usage.summary(status.usage, status.model_name, os.time())
  for _, text in ipairs(texts) do
    local width = vim.fn.strdisplaywidth(text)
    if width <= room + spare then return segment(group, text), width > room end
  end
  if urgent then return segment(group, texts[#texts]), spare > 0 end
end

local function context_count(surface)
  local count = 0
  local document = surface and surface.compose
  for _ in pairs(document and document.items or {}) do
    count = count + 1
  end
  return count
end

-- One tab per chat of the window: its number, its title and what it does.
local function tab(surface, index, chat, title_width)
  local title = chat.session_id ~= nil and session_title.title(chat.session_id) or "new chat"
  if vim.fn.strdisplaywidth(title) > title_width then
    title = vim.fn.strcharpart(title, 0, math.max(1, title_width - 1)) .. "…"
  end
  local current = chat == surface.deck.current
  local state = chat.session_id ~= nil and runtime.status(chat.session_id).execution_state or nil
  local group, glyph = nil, nil
  if state == "running" then
    group, glyph = "DiagnosticWarn", "◌"
  elseif state == "failed" then
    group, glyph = "DiagnosticError", "×"
  elseif chat.unread then
    group, glyph = "DiagnosticInfo", "●"
  end
  return string.format("%%%d@v:lua.PhenixChatTab@", surface.id * 1000 + index)
    .. segment(current and "TabLineSel" or "WinBar", string.format(" %d %s ", index, title))
    .. (glyph and ""
      .. segment(group, glyph .. " ") or "")
    .. "%X"
end

---Click on a tab: show its chat. The middle button takes it out of the window.
function _G.PhenixChatTab(id, _, button)
  local surface = require("phenix_nvim.sidebar").surface_by_id(math.floor(id / 1000))
  if surface == nil then
    return
  end
  vim.schedule(function()
    require("phenix_nvim.sidebar").cycle_chat(0, surface, id % 1000)
    if button == "m" then
      require("phenix_nvim.actions").close_session()
    end
  end)
end

-- The tabs in at most `room` cells, always with the shown one.
local function tabs(surface, room)
  local chats = surface.deck.chats
  local shown = 1
  for index, chat in ipairs(chats) do
    if chat == surface.deck.current then shown = index end
  end
  -- Long titles shrink first, then the tabs far from the shown one go.
  for _, width in ipairs({ 24, 16, 10 }) do
    local parts = {}
    for index, chat in ipairs(chats) do parts[index] = tab(surface, index, chat, width) end
    local value = table.concat(parts)
    if displayed_width(value) <= room then return value end
  end
  local first, last = shown, shown
  local value = tab(surface, shown, chats[shown], math.max(6, math.min(16, room - 10)))
  local grown = true
  while grown do
    grown = false
    for _, side in ipairs({ -1, 1 }) do
      local index = side < 0 and first - 1 or last + 1
      if chats[index] ~= nil then
        local part = tab(surface, index, chats[index], 10)
        local wider = side < 0 and part .. value or value .. part
        if displayed_width(wider) + 4 <= room then
          value, grown = wider, true
          if side < 0 then first = index else last = index end
        end
      end
    end
  end
  return (first > 1 and segment("Comment", "‹ ") or "") .. value
    .. (last < #chats and segment("Comment", " ›") or "")
end

local function transcript_value(surface)
  local status = runtime.status(surface and surface.session_id or nil)
  local connection_group, connection_text = connection(status)
  local execution_group, execution_text = execution(status, surface)
  local several = surface ~= nil and surface.deck ~= nil and #surface.deck.chats > 1
  local parts = { several and "" or segment("Title", " Phenix ") }
  -- A working connection is not worth space that the model or the tabs need.
  if status.connection ~= "ready"
    or not several and (status.session_id == nil or surface_width(surface) >= 60) then
    table.insert(parts, " ")
    table.insert(parts, segment(connection_group, connection_text))
  end
  local session = not several and session_label(status, surface) or nil
  if several then
    -- A tab shows what its chat does.
    execution_text = nil
  end
  if session ~= nil then
    table.insert(parts, "  ·  ")
    table.insert(parts, segment("Identifier", session))
  end
  local execution_at
  if execution_text ~= nil then
    table.insert(parts, "  ·  " .. segment(execution_group, execution_text))
    execution_at = #parts
  end

  local right = {}
  local model = model_label(status, surface)
  local routing = routing_label(status, surface)
  if model ~= nil then
    table.insert(right, segment("Special", model))
  end
  if routing ~= nil then
    table.insert(right, segment("Comment", routing))
  end
  -- Separator, edges and a gap to the left side.
  local taken = displayed_width(table.concat(parts) .. table.concat(right, "  ·  ")) + 8
  -- That nothing is running is not worth space that a limit needs.
  local spare = execution_text == "settled" and displayed_width(parts[execution_at]) or 0
  local limits, crowded = usage_label(status, surface, surface_width(surface) - taken, spare)
  if limits ~= nil then
    table.insert(right, limits)
    if crowded then table.remove(parts, execution_at) end
  end
  if several then
    local room = surface_width(surface) - displayed_width(table.concat(right, "  ·  ")) - 3
    -- The model has to go where two tabs would not fit beside it.
    -- Only a limit that is close or reached stays.
    if room < 28 then
      local group, texts, urgent = usage.summary(status.usage, status.model_name, os.time())
      right = urgent and surface_is_active(surface, status) and { segment(group, texts[#texts]) } or {}
      room = surface_width(surface) - displayed_width(right[1] or "") - 3
    end
    table.insert(parts, 2, tabs(surface, room - displayed_width(table.concat(parts))))
  end
  if #right > 0 then
    table.insert(parts, "%=")
    table.insert(parts, " ")
    table.insert(parts, table.concat(right, "  ·  "))
    table.insert(parts, " ")
  end
  return table.concat(parts)
end

local function worker_count(session_id)
  local count, running = 0, 0
  for _, agent in pairs(runtime.workers ~= nil and runtime.workers(session_id) or {}) do
    if agent.state ~= "stopped" then
      count = count + 1
      if agent.state == "running" then running = running + 1 end
    end
  end
  return count, running
end

local function compose_value(surface)
  local count = context_count(surface)
  local parts = { segment("Title", " Prompt ") }
  if count > 0 then
    table.insert(parts, "  ·  ")
    table.insert(parts, segment("Comment", string.format("%d attached", count)))
  end
  local status = runtime.status(surface and surface.session_id or nil)
  if (status.queued or 0) > 0 then
    table.insert(parts, "  ·  ")
    table.insert(parts, segment("DiagnosticWarn", string.format("%d waiting", status.queued)))
  end
  local workers, running = worker_count(surface and surface.session_id)
  if workers > 0 and status.connection == "ready" then
    table.insert(parts, "%=")
    table.insert(parts, segment(running > 0 and "DiagnosticWarn" or "Comment", string.format(
      "%d %s · %d running ", workers, workers == 1 and "sub-session" or "sub-sessions", running)))
  end
  if status.connection ~= "ready" then
    local group, text = connection(status)
    table.insert(parts, "%=")
    table.insert(parts, " ")
    table.insert(parts, segment(group, text))
    table.insert(parts, " ")
  end
  return table.concat(parts)
end

local function refresh_window(win, view)
  if not valid(win) then
    attached[win] = nil
    return
  end
  vim.wo[win].winbar = view.role == "compose" and compose_value(view.surface) or transcript_value(view.surface)
end

local function maybe_stop_listener()
  if next(attached) == nil and stop_listener ~= nil then
    stop_listener()
    stop_listener = nil
  end
end

function M.refresh()
  for win, view in pairs(attached) do
    refresh_window(win, view)
  end
  maybe_stop_listener()
end

function M.attach(transcript, compose, surface)
  if valid(transcript) then
    attached[transcript] = { role = "transcript", surface = surface }
  end
  if valid(compose) then
    attached[compose] = { role = "compose", surface = surface }
  end
  if stop_listener == nil and next(attached) ~= nil then
    stop_listener = runtime.on_event(function(kind)
      if kind == "status" or kind == "sessions" then
        M.refresh()
      end
    end)
  end
  M.refresh()
end

function M.detach(transcript, compose)
  if transcript == nil and compose == nil then
    attached = {}
  else
    if transcript ~= nil then
      attached[transcript] = nil
    end
    if compose ~= nil then
      attached[compose] = nil
    end
  end
  maybe_stop_listener()
end

return M
