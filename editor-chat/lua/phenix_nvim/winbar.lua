-- What the two parts of a chat say about themselves. The transcript's bar is
-- about the session: its tab, what it does, its agents. The prompt's bar is
-- about the next message: the model, what pays for it, how much of that is
-- left, and what goes along. Nothing is in both.
local colors = require("phenix_nvim.ui.colors")
local runtime = require("phenix_nvim.runtime")
local session_title = require("phenix_nvim.session_title")
local usage = require("phenix_nvim.usage")
local waiting = require("phenix_nvim.waiting")

local M = {}
local attached = {}
local stop_listener

local LEVELS = usage.LEVELS

-- A piece of a bar is { text, highlight group }, as in the title of a window.
---@alias phenix.BarPart { [1]: string, [2]: string }

local function valid(win)
  return win ~= nil and vim.api.nvim_win_is_valid(win)
end

local function short(value, limit)
  value = vim.trim(tostring(value or ""):gsub("[%c%s]+", " "))
  if vim.fn.strdisplaywidth(value) <= limit then
    return value
  end
  return vim.fn.strcharpart(value, 0, math.max(1, limit - 1)) .. "…"
end

local function segment(group, text)
  if text == nil or text == "" then
    return ""
  end
  return "%#" .. group .. "#" .. text:gsub("%%", "%%%%") .. "%#WinBar#"
end

local function format(parts)
  return table.concat(vim.tbl_map(function(part) return segment(part[2], part[1]) end, parts))
end

local function width_of(parts)
  local width = 0
  for _, part in ipairs(parts) do width = width + vim.fn.strdisplaywidth(part[1]) end
  return width
end

---Items with a dot between them.
local function joined(items)
  local parts = {}
  for _, item in ipairs(items) do
    if #parts > 0 then table.insert(parts, { " · ", "PhenixMuted" }) end
    table.insert(parts, item)
  end
  return parts
end

---Like every line of a chat, a row starts at the left edge.
---The first pair of a left and a right side that fits, on one row of `width`.
---@param choices { [1]: phenix.BarPart[], [2]: phenix.BarPart[] }[] the best one first
local function row(choices, width)
  for index, choice in ipairs(choices) do
    local left, right = choice[1], choice[2]
    local gap = width - 1 - width_of(left) - width_of(right)
    if gap >= (#left > 0 and #right > 0 and 2 or 0) or index == #choices then
      local parts = vim.list_extend({}, left)
      table.insert(parts, { (" "):rep(math.max(1, gap)), "WinBar" })
      vim.list_extend(parts, right)
      table.insert(parts, { " ", "WinBar" })
      return parts
    end
  end
end

-- A chat without a session has only the connection and the model it will use.
local function status_of(surface)
  local status = runtime.status(surface.session_id)
  if surface.session_id == nil then
    return vim.tbl_extend("error", { connection = status.connection, error = status.error },
      runtime.next_message and runtime.next_message() or {})
  end
  return status
end

local BLOCKS = { ["sign-in"] = "sign-in needed", review = "review needed" }

---What the session does, and why it does not go on.
---@return string group, string text, string? reason
local function activity(status)
  local agent = status.agent or {}
  if status.connection == "failed" then
    local problem = status.error
    return "DiagnosticError", "× blocked", type(problem) == "table" and problem.message or problem
  elseif status.connection == "connecting" then
    return "DiagnosticWarn", "◌ connecting"
  elseif status.connection ~= "ready" then
    return "PhenixMuted", "○ not connected"
  elseif status.asks then
    return "DiagnosticInfo", "◆ waiting for you"
  elseif waiting.waits(agent) then
    return "DiagnosticWarn", "◌ waits for usage", "tries again at " .. waiting.next_try(agent)
  elseif status.refused and status.execution_state ~= "running" then
    -- The prompt's bar says which limit and until when.
    return "DiagnosticError", "× blocked"
  elseif agent.state == "blocked" then
    return "DiagnosticError", "× blocked", BLOCKS[agent.blocked] or agent.problem
  elseif agent.state == "waiting" then
    return "DiagnosticWarn", "◌ waiting for a free slot"
  elseif agent.state == "stopping" or agent.state == "switching" then
    return "DiagnosticWarn", agent.state == "stopping" and "◌ stopping" or "◌ switching model"
  elseif status.execution_state == "running" then
    return "DiagnosticWarn", "◌ working"
  elseif status.execution_state == "failed" or agent.last == "failed" then
    return "DiagnosticError", "× last turn failed", agent.problem
  elseif status.execution_state == "stopped" or agent.last == "stopped" then
    return "PhenixMuted", "○ stopped"
  end
  return "DiagnosticOk", "● ready"
end

-- The other sessions that this one started, as long as something is going on
-- there. The state that needs the user most is the one worth a place.
local function agents(session_id)
  local asking, blocked, running = 0, 0, 0
  for _, agent in pairs(session_id and runtime.workers and runtime.workers(session_id) or {}) do
    if agent.asking then asking = asking + 1
    elseif agent.state == "blocked" then blocked = blocked + 1
    elseif agent.state and agent.state ~= "idle" and agent.state ~= "stopped" and agent.state ~= "stored" then
      running = running + 1
    end
  end
  local function part(number, suffix, group)
    return { string.format("%d %s%s", number, number == 1 and "agent" or "agents", suffix), group }
  end
  if asking > 0 then return part(asking, asking == 1 and " waits for you" or " wait for you", "DiagnosticInfo") end
  if blocked > 0 then return part(blocked, " blocked", "DiagnosticError") end
  return running > 0 and part(running, " running", "DiagnosticWarn") or nil
end

local function clickable(surface, index, value)
  return string.format("%%%d@v:lua.PhenixChatTab@", surface.id * 1000 + index) .. value .. "%X"
end

-- One tab per chat of the window: its number, its title and what it does.
local function tab(surface, index, chat, title_width)
  local title = short(chat.session_id ~= nil and session_title.title(chat.session_id) or "new chat",
    title_width)
  local current = chat == surface.deck.current
  local label = string.format("%d %s ", index, title)
  -- The first one starts at the left edge.
  if index > 1 then label = " " .. label end
  local parts = { { label, current and "TabLineSel" or "WinBar" } }
  -- The right side says it for the shown chat.
  if not current then
    local status = chat.session_id ~= nil and runtime.status(chat.session_id) or {}
    local glyph = status.asks and { "◆ ", "DiagnosticInfo" }
      or status.execution_state == "running" and { "◌ ", "DiagnosticWarn" }
      or (status.execution_state == "failed" or status.agent and status.agent.state == "blocked")
        and { "× ", "DiagnosticError" }
      or chat.unread and { "● ", "DiagnosticInfo" }
    if glyph then table.insert(parts, glyph) end
  end
  table.insert(parts, { "│", "PhenixMuted" })
  return clickable(surface, index, format(parts)), width_of(parts)
end

---Click on a tab: show its chat. The middle button takes it out of the window.
---The place behind the last tab opens a new chat.
function _G.PhenixChatTab(id, _, button)
  local sidebar = require("phenix_nvim.sidebar")
  local surface = sidebar.surface_by_id(math.floor(id / 1000))
  if surface == nil then
    return
  end
  vim.schedule(function()
    if id % 1000 == 0 then
      sidebar.focus_compose(surface)
      require("phenix_nvim.actions").empty_session()
      return
    end
    sidebar.cycle_chat(0, surface, id % 1000)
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
  for _, title_width in ipairs({ 24, 16, 10 }) do
    local parts, total = {}, 3
    for index, chat in ipairs(chats) do
      local value, width = tab(surface, index, chat, title_width)
      parts[index], total = value, total + width
    end
    if total <= room then
      return table.concat(parts) .. clickable(surface, 0, segment("PhenixMuted", " + ")), total
    end
  end
  local first, last = shown, shown
  local value, total = tab(surface, shown, chats[shown], math.max(6, math.min(16, room - 10)))
  local grown = true
  while grown do
    grown = false
    for _, side in ipairs({ -1, 1 }) do
      local index = side < 0 and first - 1 or last + 1
      if chats[index] ~= nil then
        local part, width = tab(surface, index, chats[index], 10)
        if total + width + 4 <= room then
          value, total, grown = side < 0 and part .. value or value .. part, total + width, true
          if side < 0 then first = index else last = index end
        end
      end
    end
  end
  if first > 1 then value, total = segment("PhenixMuted", "‹ ") .. value, total + 2 end
  if last < #chats then value, total = value .. segment("PhenixMuted", " ›"), total + 2 end
  return value, total
end

local function transcript_value(surface, width)
  local status = status_of(surface)
  local group, text, reason = activity(status)
  local workers = agents(surface.session_id)
  local plain = { text, group }
  local choices = {}
  if reason ~= nil and reason ~= "" then
    for _, limit in ipairs({ 60, 30, 16 }) do
      table.insert(choices, joined({ { text .. ": " .. short(reason, limit), group }, workers }))
    end
  end
  table.insert(choices, joined({ plain, workers }))
  table.insert(choices, { plain })
  -- The shown tab and, if there are more, a second one.
  local needed = #surface.deck.chats > 1 and 28 or 14
  for index, right in ipairs(choices) do
    local room = width - width_of(right) - 2
    if room >= needed or index == #choices then
      if room < needed and text == "● ready" then right, room = {}, width end
      local value, used = tabs(surface, room)
      return value .. (" "):rep(math.max(1, width - used - width_of(right) - 1)) .. format(right)
    end
  end
end

---@return phenix.BarPart[] meter with a space behind it, if there is one
local function meter(limit, cells)
  local parts = usage.meter(limit, cells)
  if #parts > 0 then parts[#parts + 1] = { " ", "WinBar" } end
  return parts
end

local function model_row(status, limit, width)
  local provider, model = (status.model_name or ""):match("^(.-) / ([^/].*)$")
  model = model or status.model_name
  local name = model and model ~= "" and { short(model, 40), "Special" } or { "Prompt", "Title" }
  local billed = joined({ name, provider and { short(provider, 24), "PhenixMuted" } })
  if limit == nil or limit.label == nil then
    return row({ { billed, {} }, { { name }, {} },
      { { { short(name[1], width - 3), name[2] } }, {} } }, width)
  end
  local group = LEVELS[limit.level]
  local function left(cells, text)
    return vim.list_extend(meter(limit, cells), { { text, group } })
  end
  local long = limit.label .. " " .. limit.left
  local choices = {
    { billed, left(10, long) }, { billed, left(5, long) }, { billed, left(5, limit.left) },
    { { name }, left(5, limit.left) }, { { name }, left(0, limit.left) },
  }
  -- Without room, a limit that is close or reached matters more than the full name.
  if limit.level ~= "ok" then
    local room = width - 4 - vim.fn.strdisplaywidth(limit.left)
    table.insert(choices, { { { short(name[1], room), name[2] } }, left(0, limit.left) })
  else
    table.insert(choices, { { { short(name[1], width - 3), name[2] } }, {} })
  end
  return row(choices, width)
end

local function next_message_row(status, limit, width)
  local along = (status.queued or 0) > 0 and { { status.queued .. " queued", "DiagnosticWarn" } } or {}
  if limit ~= nil and limit.level == "reached" then
    local group = LEVELS.reached
    local what = (limit.label and limit.label .. " limit" or "Usage limit") .. " reached"
    local when = limit.reset and " · resets " .. limit.reset or ""
    local help = waiting.waits(status.agent) and " · :Phenix cancel for choices" or " · :Phenix model to switch"
    local texts = { what .. when .. help, what .. when,
      limit.reset and "limit until " .. limit.reset or "limit reached" }
    local choices = {}
    for _, text in ipairs(texts) do table.insert(choices, { { { text, group } }, along }) end
    for _, text in ipairs(texts) do table.insert(choices, { { { text, group } }, {} }) end
    return row(choices, width)
  end
  local reset = limit and limit.reset
    and { { "resets " .. limit.reset, limit.level == "low" and LEVELS.low or "PhenixMuted" } } or {}
  if #along == 0 and #reset == 0 then return nil end
  return row({ { along, reset }, { {}, reset }, { along, {} } }, width)
end

---@return phenix.BarPart[][] rows one or two
local function prompt_rows(surface, width)
  local status = status_of(surface)
  local limit = usage.summary(status.usage, status.model_name, os.time())
  return { model_row(status, limit, width), next_message_row(status, limit, width) }
end

---The row above the prompt's window bar, if there is enough for two.
---@return table[]? title for `nvim_win_set_config`
---@return table? edge what the border above the window consists of
function M.prompt_title(surface, width)
  local rows = prompt_rows(surface, width)
  if rows[2] == nil then return nil end
  -- The colors lie on the background of the bar below.
  local title = vim.tbl_map(function(part) return { part[1], { "WinBar", part[2] } } end, rows[1])
  -- Neovim starts a title one cell in and shows the border before it. So the
  -- border is the first character, and the title covers the rest of it.
  local text, group = rows[1][1][1], rows[1][1][2]
  local first = vim.fn.strcharpart(text, 0, 1, true)
  -- A border can't be wider than a cell.
  if vim.fn.strdisplaywidth(first) ~= 1 then return title, { " ", "WinBar" } end
  title[1][1] = text:sub(#first + 1)
  return title, { first, colors.ON_BAR[group] or "WinBar" }
end

local function refresh_window(win, view)
  if not valid(win) then
    attached[win] = nil
    return
  end
  local width = vim.api.nvim_win_get_width(win)
  local value
  if view.role == "compose" then
    local rows = prompt_rows(view.surface, width)
    -- Placing the window is not free, and the state changes with every word.
    local title = rows[2] and format(rows[1]) or ""
    if title ~= view.title then
      view.title = title
      view.place()
    end
    -- A very low window has no title. There the model matters most.
    value = format(vim.api.nvim_win_get_config(win).title and rows[2] or rows[1])
  else
    value = transcript_value(view.surface, width)
  end
  if vim.wo[win].winbar ~= value then vim.wo[win].winbar = value end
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

---The bar of the window with what is attached to the prompt.
function M.attachments(count, width)
  local title = { { "Attached", "WinBar" }, { " " .. count, "PhenixMuted" } }
  local keys = { { "dd removes ", "PhenixMuted" } }
  local gap = width - width_of(title) - width_of(keys)
  if gap < 1 then return format(title) end
  return format(title) .. (" "):rep(gap) .. format(keys)
end

---@param place fun() puts the prompt's window where it belongs, with `M.prompt_title`
function M.attach(transcript, compose, surface, place)
  if valid(transcript) then
    attached[transcript] = { role = "transcript", surface = surface }
  end
  if valid(compose) then
    attached[compose] = { role = "compose", surface = surface, place = place }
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
