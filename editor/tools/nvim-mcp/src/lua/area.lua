-- The screen area of a window with its border: column, row, width, height.
local wanted = vim.json.decode((...))
local window = wanted.window
if wanted.buffer then
  -- Several windows may show it. The current one counts first.
  local current = vim.api.nvim_win_get_buf(0) == wanted.buffer
  window = current and 0 or vim.fn.bufwinid(wanted.buffer)
  assert(window ~= -1, "no window of this tab page shows buffer " .. wanted.buffer)
end
window = window == 0 and vim.api.nvim_get_current_win() or window
assert(vim.api.nvim_win_is_valid(window), "there is no window " .. window)
assert(vim.api.nvim_win_get_tabpage(window) == vim.api.nvim_get_current_tabpage(), "the window is in another tab page")
-- The corner of the border, if there is one. Its sides are listed clockwise from
-- the top left corner, and any of them may be missing.
local position = vim.fn.win_screenpos(window)
local border = vim.api.nvim_win_get_config(window).border
local function side(index)
  local part = type(border) == "table" and border[index] or ""
  part = type(part) == "table" and part[1] or part
  return part ~= "" and 1 or 0
end
return vim.json.encode({
  math.max(position[2] - 1, 0),
  math.max(position[1] - 1, 0),
  vim.api.nvim_win_get_width(window) + side(8) + side(4),
  vim.api.nvim_win_get_height(window) + side(2) + side(6),
})
