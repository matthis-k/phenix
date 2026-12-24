-- Whether some window of the current tab page is what was asked for.
local wanted = vim.json.decode((...))
local function has(text, part)
  return part == nil or text:find(part, 1, true) ~= nil
end
for _, window in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
  local buffer = vim.api.nvim_win_get_buf(window)
  local config = vim.api.nvim_win_get_config(window)
  local title = config.title or ""
  if type(title) == "table" then
    title = table.concat(vim.tbl_map(function(chunk)
      return chunk[1]
    end, title))
  end
  if
    not config.hide
    and (wanted.filetype == nil or vim.bo[buffer].filetype == wanted.filetype)
    and has(title, wanted.title)
    and has(vim.api.nvim_buf_get_name(buffer), wanted.name)
    and (wanted.current == nil or (window == vim.api.nvim_get_current_win()) == wanted.current)
  then
    return "true"
  end
end
return "false"
