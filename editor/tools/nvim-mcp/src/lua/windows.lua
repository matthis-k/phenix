-- Every window of the current tab page, in the order they are stacked.
local current = vim.api.nvim_get_current_win()
local function plain(text)
  if type(text) ~= "table" then
    return text
  end
  return table.concat(vim.tbl_map(function(chunk)
    return chunk[1]
  end, text))
end
local windows = {}
for _, window in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
  local config = vim.api.nvim_win_get_config(window)
  if not config.hide then
    local buffer = vim.api.nvim_win_get_buf(window)
    local position = vim.fn.win_screenpos(window)
    windows[#windows + 1] = {
      window = window,
      current = window == current or nil,
      floating = config.relative ~= "" or nil,
      focusable = config.focusable,
      zindex = config.zindex,
      title = plain(config.title),
      footer = plain(config.footer),
      -- Column and row, counted from 0 as in `act`.
      at = { position[2] - 1, position[1] - 1 },
      size = { vim.api.nvim_win_get_width(window), vim.api.nvim_win_get_height(window) },
      cursor_line = vim.api.nvim_win_get_cursor(window)[1],
      buffer = buffer,
      name = vim.api.nvim_buf_get_name(buffer),
      filetype = vim.bo[buffer].filetype,
      buftype = vim.bo[buffer].buftype,
      modifiable = vim.bo[buffer].modifiable,
      lines = vim.api.nvim_buf_line_count(buffer),
    }
  end
end
table.sort(windows, function(a, b)
  return (a.zindex or 0) < (b.zindex or 0)
end)
return vim.json.encode(windows)
