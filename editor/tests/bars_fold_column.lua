local actions = require("phenix.bars.actions")
local win = vim.api.nvim_get_current_win()
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "a", "b", "c", "d", "e", "f", "g", "h" })
vim.wo.foldmethod = "manual"
vim.wo.foldlevel = 99
vim.wo.foldenable = true
vim.wo.foldcolumn = "1"
vim.wo.relativenumber = true
vim.wo.cursorline = false
vim.opt_local.fillchars = { foldopen = "v", foldclose = ">" }
vim.cmd("3,4fold")
vim.cmd("2,4fold")
vim.cmd("5,7fold")
vim.cmd("normal! zR")

vim.cmd.redraw({ bang = true })
local first_row, first_col = unpack(vim.fn.win_screenpos(win))
-- Empty sign columns may be hidden, so locate the fold column by its caret.
local fold_col = first_col
while fold_col < first_col + 8 and vim.fn.screenstring(first_row + 1, fold_col) ~= "v" do
  fold_col = fold_col + 1
end

local function carets(rows)
  vim.cmd.redraw({ bang = true })
  local text = ""
  for row = 0, rows - 1 do
    text = text .. vim.fn.screenstring(first_row + row, fold_col)
  end
  return text
end
assert(carets(8) == " vv v   ", "only fold starts may show a caret, got '" .. carets(8) .. "'")

-- Lines whose fold cell looks like the one next to the cursor.
local function highlighted(cursor)
  vim.api.nvim_win_set_cursor(win, { cursor, 0 })
  vim.cmd.redraw({ bang = true })
  local plain = vim.fn.screenattr(first_row, fold_col)
  local lines = {}
  for line = 2, 8 do
    if vim.fn.screenattr(first_row + line - 1, fold_col) ~= plain then
      lines[#lines + 1] = line
    end
  end
  return table.concat(lines, ",")
end
assert(highlighted(2) == "2,3,4", "outer fold must be highlighted with its nested fold, got " .. highlighted(2))
assert(highlighted(4) == "3,4", "only the innermost fold must be highlighted, got " .. highlighted(4))
assert(highlighted(6) == "5,6,7", "an adjacent fold must not be highlighted, got " .. highlighted(6))
assert(highlighted(8) == "", "nothing must be highlighted outside folds, got " .. highlighted(8))

local getmousepos = vim.fn.getmousepos
local ok, err = pcall(function()
  local function click(line)
    vim.fn.getmousepos = function()
      return { winid = win, line = line }
    end
    actions.toggle_mouse_fold()
  end
  click(6)
  assert(vim.fn.foldclosed(6) == -1, "a click beside a caret must do nothing")
  click(5)
  assert(vim.fn.foldclosed(6) == 5 and vim.fn.foldclosed(2) == -1, "a click must close only its fold")
  assert(carets(6) == " vv > ", "a closed fold must show the closed caret")
  click(5)
  assert(vim.fn.foldclosed(5) == -1, "a click must open a closed fold")
end)
vim.fn.getmousepos = getmousepos
assert(ok, tostring(err))
print("phenix-bars fold column checks passed")
