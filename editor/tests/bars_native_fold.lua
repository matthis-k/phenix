local bars = require("phenix.bars")
local column = require("phenix.bars.statuscolumn")
local actions = require("phenix.bars.actions")
local win = vim.api.nvim_get_current_win()
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "a", "b", "c", "d", "e", "f", "g", "h" })
vim.wo.foldmethod = "manual"
vim.wo.foldlevel = 99
vim.wo.foldenable = true
vim.wo.foldcolumn = "2"
vim.opt_local.fillchars = { foldopen = "-", foldclose = "+", foldsep = "|" }
vim.cmd("3,4fold")
vim.cmd("2,4fold")
vim.cmd("5,7fold")
vim.cmd("normal! zR")
assert(vim.fn.foldlevel(2) == 1 and vim.fn.foldlevel(5) == 1 and vim.fn.foldlevel(3) == 2,
  "fixture needs adjacent sibling folds and a nested fold")

local format = require("phenix.bars.defaults.statuscolumn").whole
vim.g.statusline_winid = win
local rendered = bars.render_part(format)
assert(rendered:find("@v:lua.PhenixBars.click.statuscolumn_fold@", 1, true), "fold click handler missing")
assert(rendered:find("%C", 1, true), "installed fold component must delegate glyphs to Neovim")
assert(column.fold_info(5, win).start == 0, "open fold boundaries must not be guessed")

-- Statusline evaluation alone does not populate the open-fold header cells.
-- Read the drawn gutter after a redraw, with a known two-column fold width.
vim.cmd.redraw({ bang = true })
local first_row, first_col = unpack(vim.fn.win_screenpos(win))
-- Empty sign columns may be hidden, so locate the fold gutter by its glyph.
local fold_col = first_col
while fold_col < first_col + 8 and vim.fn.screenstring(first_row + 1, fold_col) ~= "-" do
  fold_col = fold_col + 1
end
local function fold_cells(line)
  local row = first_row + line - 1
  return vim.fn.screenstring(row, fold_col) .. vim.fn.screenstring(row, fold_col + 1)
end
assert(fold_cells(2) == "- " and fold_cells(5) == "- ", "both sibling headers must show the open glyph")
assert(fold_cells(3) == "|-", "nested fold header must render at its own depth")
assert(fold_cells(4) == "||" and fold_cells(6) == "| ", "continuations must not look like headers")

local getmousepos = vim.fn.getmousepos
local line = 6
local ok, err = pcall(function()
  vim.fn.getmousepos = function()
    return { winid = win, line = line, screenrow = first_row + line - 1, screencol = fold_col }
  end
  line = 5
  actions.toggle_mouse_fold()
  assert(vim.fn.foldclosed(5) == -1, "Lua callback must leave open headers to Neovim")
  line = 6
  actions.toggle_mouse_fold()
  local closed = column.fold_info(6, win)
  assert(closed.start == 5 and closed["end"] == 7, "click on continuation must close the second sibling")
  assert(vim.fn.foldclosed(2) == -1, "click must not close the first sibling")
  vim.cmd.redraw({ bang = true })
  assert(fold_cells(5) == "+ ", "a closed sibling must show the closed glyph")
  line = 5
  actions.toggle_mouse_fold()
  assert(vim.fn.foldclosed(5) == 5, "Lua callback must leave closed headers to Neovim")
  vim.cmd("5foldopen")
  vim.cmd.redraw({ bang = true })
  line = 8
  actions.toggle_mouse_fold()
  assert(vim.fn.foldclosed(5) == -1, "click outside a fold must do nothing")

  vim.opt_local.fillchars = ""
  vim.cmd.redraw({ bang = true })
  line = 6
  actions.toggle_mouse_fold()
  assert(vim.fn.foldclosed(6) == 5, "default continuation glyph must also close its fold")
  vim.cmd("5foldopen")
end)
vim.fn.getmousepos = getmousepos
assert(ok, tostring(err))
print("phenix-bars native fold regressions passed")
