-- The queue as a list beside the code.
local queue = require("phenix.queue")

local M = {}
local WIDTH = 36
local namespace = vim.api.nvim_create_namespace("phenix-queue")
local buffer, timer
-- The item on each line.
local lines_of = {}

local function window()
  if buffer == nil or not vim.api.nvim_buf_is_valid(buffer) then return nil end
  for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    if vim.api.nvim_win_get_buf(win) == buffer then return win end
  end
end

local function age(since)
  local minutes = math.floor((os.time() - since) / 60)
  if minutes < 1 then return "now" end
  if minutes < 60 then return minutes .. "m" end
  return math.floor(minutes / 60) .. "h"
end

local function short(text, width)
  text = vim.trim((text:gsub("[%c%s]+", " ")))
  if vim.fn.strdisplaywidth(text) <= width then return text end
  while vim.fn.strdisplaywidth(text) > width - 1 do
    text = vim.fn.strcharpart(text, 0, vim.fn.strchars(text) - 1)
  end
  return text .. "…"
end

function M.render()
  if buffer == nil or not vim.api.nvim_buf_is_valid(buffer) then return end
  local wins = vim.fn.win_findbuf(buffer)
  if #wins == 0 then return end
  local width = vim.api.nvim_win_get_width(wins[1])
  local items = queue.items()
  local cursors = {}
  for _, win in ipairs(wins) do
    local item = lines_of[vim.api.nvim_win_get_cursor(win)[1]]
    cursors[win] = item and item.key
  end
  local lines, marks = {}, {}
  lines_of = {}
  for _, item in ipairs(items) do
    local when = age(item.since)
    lines[#lines + 1] = (" %s %s"):format(item.glyph, short(item.title, width - 6 - #when))
    marks[#marks + 1] = { #lines - 1, 1, { end_col = 1 + #item.glyph, hl_group = item.highlight } }
    marks[#marks + 1] = { #lines - 1, 0, { virt_text = { { when .. " ", "Comment" } },
      virt_text_pos = "right_align" } }
    lines_of[#lines] = item
    lines[#lines + 1] = "   " .. short(item.reason, width - 4)
    marks[#marks + 1] = { #lines - 1, 0, { end_col = #lines[#lines], hl_group = "Comment" } }
    lines_of[#lines] = item
  end
  if #items == 0 then
    lines = { " Nothing needs you" }
    marks = { { 0, 0, { end_col = #lines[1], hl_group = "Comment" } } }
  end
  vim.bo[buffer].modifiable = true
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, lines)
  vim.bo[buffer].modifiable = false
  vim.api.nvim_buf_clear_namespace(buffer, namespace, 0, -1)
  for _, mark in ipairs(marks) do
    vim.api.nvim_buf_set_extmark(buffer, namespace, mark[1], mark[2], mark[3])
  end
  for _, win in ipairs(wins) do
    vim.wo[win][0].winbar = ("%%#Title# Needs you%%#WinBar#%s"):format(#items > 0 and " · " .. #items or "")
    -- The cursor stays on its item when others come and go.
    for line, item in pairs(lines_of) do
      if item.key == cursors[win] and line % 2 == 1 then
        pcall(vim.api.nvim_win_set_cursor, win, { line, 0 })
      end
    end
  end
end

local function open_item()
  local item = lines_of[vim.api.nvim_win_get_cursor(0)[1]]
  if item ~= nil then queue.open(item) end
end

local function move(offset)
  local line = vim.api.nvim_win_get_cursor(0)[1]
  local target = line - (line + 1) % 2 + 2 * offset * vim.v.count1
  local last = math.max(1, vim.api.nvim_buf_line_count(0) - 1)
  vim.api.nvim_win_set_cursor(0, { math.max(1, math.min(last, target)), 0 })
end

local function create()
  buffer = vim.api.nvim_create_buf(false, true)
  vim.bo[buffer].bufhidden = "hide"
  vim.bo[buffer].modifiable = false
  vim.bo[buffer].filetype = "phenix-queue"
  vim.api.nvim_buf_set_name(buffer, "phenix://queue")
  local function map(lhs, action, description)
    vim.keymap.set("n", lhs, action, { buf = buffer, silent = true, nowait = true, desc = description })
  end
  map("<CR>", open_item, "Go there")
  map("<LeftRelease>", open_item, "Go there")
  map("j", function() move(1) end, "Next")
  map("k", function() move(-1) end, "Previous")
  map("q", M.close, "Close the queue")
end

function M.close()
  local win = window()
  if win ~= nil then vim.api.nvim_win_close(win, true) end
end

function M.open()
  local win = window()
  if win ~= nil then
    vim.api.nvim_set_current_win(win)
    return
  end
  if buffer == nil or not vim.api.nvim_buf_is_valid(buffer) then create() end
  win = vim.api.nvim_open_win(buffer, true, { split = "left", win = -1, width = WIDTH })
  for name, value in pairs({ number = false, relativenumber = false, signcolumn = "no", foldcolumn = "0",
    statuscolumn = "", wrap = false, cursorline = true, winfixwidth = true, list = false,
    -- A key for the next buffer must not put a file into this narrow window.
    winfixbuf = true }) do
    vim.wo[win][0][name] = value
  end
  M.render()
  vim.api.nvim_win_set_cursor(win, { 1, 0 })
  if timer == nil then
    -- Only the ages change by themselves.
    timer = assert(vim.uv.new_timer())
    timer:start(30000, 30000, vim.schedule_wrap(M.render))
  end
end

function M.toggle()
  if window() ~= nil then M.close() else M.open() end
end

queue.on_change(M.render)

return M
