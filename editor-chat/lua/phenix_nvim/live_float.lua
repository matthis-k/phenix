-- A float whose rows follow the sessions while it is open.
local rows_of = require("phenix_nvim.transcript.rows")
local runtime = require("phenix_nvim.runtime")
local surface = require("phenix_nvim.ui.auth").surface

local M = {}
local namespace = vim.api.nvim_create_namespace("phenix-live-float")
local INTERVAL = 100

---@class phenix.LiveFloat
---@field buffer integer
---@field win integer
---@field rows phenix.Row[] each with a `key`, which keeps the cursor in place
---@field refresh fun()
---@field close fun()

---@param options { title: string, footer: string, width: integer, height: integer, filetype: string, tail?: boolean, every?: integer }
---`tail`: start at the end and stay there; `every`: also refresh after so many milliseconds
---@param content fun(width: integer): phenix.Row[], string? rows, and the text of the bar above them
---@return phenix.LiveFloat
function M.open(options, content)
  local buffer, win, close = surface(options.title, { "" }, options.width,
    { height = options.height, filetype = options.filetype })
  vim.wo[win].cursorline = true
  vim.api.nvim_win_set_config(win, { footer = " " .. options.footer .. " ", footer_pos = "left" })
  local float = { buffer = buffer, win = win, rows = {} }
  local waiting, stop, timer = false, nil, nil

  function float.close()
    if stop then stop() end
    if timer then timer:stop(); timer:close() end
    stop, timer = nil, nil
    close()
  end

  function float.refresh()
    if not vim.api.nvim_win_is_valid(win) then return end
    local before, line = float.rows, vim.api.nvim_win_get_cursor(win)[1]
    local at_end = line >= #before
    local new, bar = content(vim.api.nvim_win_get_width(win))
    -- Most of a long list stays the same.
    local first = 1
    while before[first] and new[first] and vim.deep_equal(before[first], new[first]) do first = first + 1 end
    if first <= math.max(#before, #new) or #before == 0 then
      local changed = vim.list_slice(new, first)
      vim.bo[buffer].modifiable = true
      vim.api.nvim_buf_clear_namespace(buffer, namespace, first - 1, -1)
      vim.api.nvim_buf_set_lines(buffer, first - 1, -1, false, vim.tbl_map(rows_of.line, changed))
      vim.bo[buffer].modifiable = false
      rows_of.highlight(buffer, namespace, first - 1, changed)
      float.rows = new
      local target = math.min(line, math.max(1, #new))
      if options.tail and at_end then
        target = math.max(1, #new)
      elseif before[line] then
        for index, row in ipairs(new) do
          if row.key == before[line].key then target = index break end
        end
      end
      vim.api.nvim_win_set_cursor(win, { target, 0 })
    end
    local value = bar and "%#Comment# " .. bar:gsub("%%", "%%%%") or ""
    if vim.wo[win].winbar ~= value then vim.wo[win].winbar = value end
  end

  ---@param actions table<string, fun(row: phenix.Row?)> by key
  function float.map(actions)
    for key, action in pairs(actions) do
      vim.keymap.set("n", key, function()
        action(float.rows[vim.api.nvim_win_get_cursor(win)[1]])
      end, { buffer = buffer, silent = true, nowait = true })
    end
  end

  float.map({ q = float.close, ["<Esc>"] = float.close })
  stop = runtime.on_event(function(kind)
    if waiting or kind ~= "sessions" and kind ~= "status" then return end
    waiting = true
    vim.defer_fn(function()
      waiting = false
      float.refresh()
    end, INTERVAL)
  end)
  if options.every then
    timer = assert(vim.uv.new_timer())
    timer:start(options.every, options.every, vim.schedule_wrap(float.refresh))
  end
  vim.api.nvim_create_autocmd("WinClosed", { pattern = tostring(win), once = true, callback = float.close })
  float.refresh()
  return float
end

return M
