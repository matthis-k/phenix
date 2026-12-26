-- Both sides of one whole file in a tab of its own, for more context than the
-- page has and for language servers.
local git = require("phenix.review.git")

local M = {}

---@class phenix.review.View
---@field review phenix.review.Review
---@field path string
---@field paths { old: string, new: string } two names if it was renamed
---@field tab integer
---@field windows { old: integer, new: integer }
---@field files { old: integer, new: integer }
---@field wrap boolean
---@field diffopt string the user's

-- Without the user's options that hide changes, such as `iwhite`.
local DIFFOPT = "internal,filler,closeoff,indent-heuristic,inline:word,algorithm:histogram,linematch:60,context:6"

local namespace = vim.api.nvim_create_namespace("phenix-review-code")
local cut_namespace = vim.api.nvim_create_namespace("phenix-review-cut")
local group = vim.api.nvim_create_augroup("phenix-review-code", { clear = true })
---@type table<integer, phenix.review.View> by tab
local views = {}

local function warn(text) vim.notify(text, vim.log.levels.WARN, { title = "Review" }) end

-- Mark the lines that the user commented on.
local function decorate(view)
  for side, buffer in pairs(view.files) do
    vim.api.nvim_buf_clear_namespace(buffer, namespace, 0, -1)
    for _, note in ipairs(view.review.record.notes) do
      for _, ref in ipairs(note.refs) do
        if ref.first and ref.path == view.paths[side] and ref.side == side and ref.commit == view.review.change.commit then
          for line = ref.first, math.min(ref.last, vim.api.nvim_buf_line_count(buffer)) do
            vim.api.nvim_buf_set_extmark(buffer, namespace, line - 1, 0,
              { sign_text = "●", sign_hl_group = "PhenixReviewNote" })
          end
        end
      end
    end
  end
end

-- Mark changed lines that go on beyond the edge of the window, whether or not the
-- part out of sight is what changed.
local function mark_cut(view)
  for side, buffer in pairs(view.files) do
    vim.api.nvim_buf_clear_namespace(buffer, cut_namespace, 0, -1)
    local info = vim.fn.getwininfo(view.windows[side])[1]
    local scroll = vim.api.nvim_win_call(view.windows[side], vim.fn.winsaveview)
    local edge = info.width - info.textoff + scroll.leftcol
    local function check(line)
      local text = vim.api.nvim_buf_get_lines(buffer, line - 1, line, false)[1]
      if text == nil then return end
      local width = vim.api.nvim_win_call(view.windows[side], function() return vim.fn.strdisplaywidth(text) end)
      if width > edge then
        -- The mark itself covers some columns, too.
        local hidden = width - edge + #tostring(width - edge) + 4
        vim.api.nvim_buf_set_extmark(buffer, cut_namespace, line - 1, 0, {
          virt_text = { { (" +%d ›"):format(hidden), "PhenixReviewCut" } },
          virt_text_pos = "right_align", priority = 5000,
        })
      end
    end
    for _, hunk in ipairs(view.wrap and {} or view.review.hunks) do
      if hunk.path == view.path then
        for _, line in ipairs(hunk.lines[side]) do check(line) end
        -- Git names no lines if an attribute calls the file binary.
        if #hunk.lines.old + #hunk.lines.new == 0 then
          for line = 1, vim.api.nvim_buf_line_count(buffer) do check(line) end
        end
      end
    end
  end
end

local map_keys

local function code_buffer(view, side)
  local change, path = view.review.change, view.paths[side]
  local commit = side == "old" and change.base or change.commit
  local buffer = vim.api.nvim_create_buf(false, true)
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, git.lines(change.project, commit, path))
  vim.api.nvim_buf_set_name(buffer, ("phenix://review/%d/%s/%s"):format(buffer, commit:sub(1, 8), path))
  vim.bo[buffer].bufhidden = "hide"
  vim.bo[buffer].modifiable = false
  -- Language servers ignore buffers that are no files. They could run build
  -- scripts that the agent wrote, so the user starts them with `gl`.
  -- Plugins that draw something nicer than the text look at 'filetype', so the
  -- buffer has only colors.
  local filetype = vim.filetype.match({ filename = path, buf = buffer })
  if filetype ~= nil and not pcall(vim.treesitter.start, buffer, vim.treesitter.language.get_lang(filetype)) then
    vim.bo[buffer].syntax = filetype
  end
  map_keys(view, buffer)
  return buffer
end

local function put(view, side, buffer)
  local win = view.windows[side]
  vim.api.nvim_win_call(win, function() vim.cmd.diffoff() end)
  vim.api.nvim_win_set_buf(win, buffer)
  vim.api.nvim_win_call(win, function() vim.cmd.diffthis() end)
  local name = side == "old" and "Before" or "After"
  if vim.bo[buffer].buftype == "" then name = view.review.change.session and "After, the agent's file" or "After, your file" end
  local options = { number = true, relativenumber = false, wrap = view.wrap, signcolumn = "yes:1", list = true,
    -- Text may not hide beyond the edge.
    listchars = "tab:  ,extends:›,precedes:‹,nbsp:␣", foldcolumn = "0", spell = false,
    conceallevel = 0, statuscolumn = "",
    winbar = ("%%#Title# %s%%#WinBar# · %s"):format(name, (view.paths[side]:gsub("%%", "%%%%"))) }
  for option, value in pairs(options) do vim.wo[win][0][option] = value end
end

local function toggle_wrap(view)
  view.wrap = not view.wrap
  for _, side in ipairs({ "old", "new" }) do vim.wo[view.windows[side]][0].wrap = view.wrap end
  mark_cut(view)
end

-- The same text as a real file, so that language servers work on it.
local function use_servers(view)
  local change = view.review.change
  local file = view.files
  if vim.bo[file.new].buftype == "" then return end
  local path = change.directory and vim.fs.joinpath(change.directory, view.path)
  if path == nil or vim.uv.fs_stat(path) == nil then return warn("The file is not there") end
  if vim.fn.bufloaded(path) == 1 then return warn("You have the file open already") end
  -- Compare before it becomes a buffer, because that starts the servers.
  if not vim.deep_equal(vim.fn.readfile(path), git.lines(change.project, change.commit, view.path)) then
    return warn("The file differs from what this review shows")
  end
  local buffer = vim.fn.bufadd(path)
  vim.fn.bufload(buffer)
  vim.bo[buffer].modifiable = false
  map_keys(view, buffer)
  local scroll = vim.api.nvim_win_call(view.windows.new, vim.fn.winsaveview)
  file.new = buffer
  put(view, "new", buffer)
  if vim.bo[buffer].filetype == "" then
    vim.api.nvim_win_call(view.windows.new, function() vim.cmd.filetype("detect") end)
  end
  -- The configuration stops plugins that draw something nicer than the text.
  vim.api.nvim_exec_autocmds("User", { pattern = "PhenixReviewFile", modeline = false, data = { buffer = buffer } })
  vim.api.nvim_win_call(view.windows.new, function() vim.fn.winrestview(scroll) end)
  decorate(view)
  mark_cut(view)
end

local function write_comment(view)
  local buffer = vim.api.nvim_get_current_buf()
  local first, last = vim.fn.line("v"), vim.fn.line(".")
  if first > last then first, last = last, first end
  if vim.fn.mode() ~= "n" then vim.cmd.normal({ vim.keycode("<Esc>"), bang = true }) end
  view.review.comment({ {
    path = view.paths[buffer == view.files.old and "old" or "new"], side = buffer == view.files.old and "old" or "new", first = first, last = last,
    commit = view.review.change.commit, code = vim.api.nvim_buf_get_lines(buffer, first - 1, last, false),
  } })
end

local function forget(view)
  if views[view.tab] ~= view then return end
  views[view.tab], view.review.view = nil, nil
  for _, buffer in pairs(view.files) do
    if not vim.api.nvim_buf_is_valid(buffer) then
      -- Nothing to do.
    elseif vim.bo[buffer].buftype == "" and (vim.bo[buffer].modified or #vim.fn.win_findbuf(buffer) > 0) then
      -- The user went on to work with this file.
      vim.bo[buffer].modifiable = true
    else
      -- Also the agent's file, which the user must not edit by accident.
      pcall(vim.api.nvim_buf_delete, buffer, { force = true })
    end
  end
end

---@param view phenix.review.View
function M.close(view)
  if vim.api.nvim_tabpage_is_valid(view.tab) then
    vim.cmd.tabclose(vim.api.nvim_tabpage_get_number(view.tab))
  end
  forget(view)
end

function map_keys(view, buffer)
  local function map(lhs, action, description, modes)
    vim.keymap.set(modes or "n", lhs, function() action(view) end,
      { buf = buffer, silent = true, nowait = true, desc = "Review: " .. description })
  end
  map("c", write_comment, "comment on these lines", { "n", "x" })
  map("gw", toggle_wrap, "wrap long lines")
  map("gl", use_servers, "use language servers")
  map("q", M.close, "back to the page")
end

---@param review phenix.review.Review
---@param path string
---@param side "old"|"new"
---@param line integer
---@param servers? boolean start language servers
function M.open(review, path, side, line, servers)
  if review.change.texts ~= nil then return warn("A patch has only the lines on the page") end
  if review.view ~= nil then M.close(review.view) end
  vim.cmd.tabnew()
  local empty = vim.api.nvim_get_current_buf()
  vim.bo[empty].bufhidden = "wipe"
  local old = vim.api.nvim_get_current_win()
  local paths = { old = path, new = path }
  for _, hunk in ipairs(review.hunks) do
    if hunk.from ~= nil and path == (side == "old" and hunk.from or hunk.path) then
      paths = { old = hunk.from, new = hunk.path }
    end
  end
  local view = { review = review, path = paths.new, paths = paths, wrap = false, tab = vim.api.nvim_get_current_tabpage(),
    windows = { old = old, new = vim.api.nvim_open_win(empty, false, { split = "right", win = old }) } }
  view.files = {}
  view.files.old, view.files.new = code_buffer(view, "old"), code_buffer(view, "new")
  view.diffopt, vim.o.diffopt = vim.o.diffopt, DIFFOPT
  views[view.tab], review.view = view, view
  put(view, "old", view.files.old)
  put(view, "new", view.files.new)
  local win = view.windows[side]
  vim.api.nvim_set_current_win(win)
  vim.api.nvim_win_set_cursor(win, { math.max(1, math.min(line, vim.api.nvim_buf_line_count(0))), 0 })
  vim.cmd("normal! zvzz")
  vim.cmd.syncbind()
  decorate(view)
  mark_cut(view)
  if servers then use_servers(view) end
end

---@param view phenix.review.View
function M.refresh(view) decorate(view) end

vim.api.nvim_create_autocmd("TabClosed", { group = group, callback = function()
  for tab, view in pairs(views) do
    if not vim.api.nvim_tabpage_is_valid(tab) then forget(view) end
  end
end })
vim.api.nvim_create_autocmd({ "WinScrolled", "WinResized" }, { group = group, callback = function()
  local view = views[vim.api.nvim_get_current_tabpage()]
  if view ~= nil then mark_cut(view) end
end })
-- `diffopt` is global, and other diffs are the user's.
vim.api.nvim_create_autocmd("TabLeave", { group = group, callback = function()
  local view = views[vim.api.nvim_get_current_tabpage()]
  if view ~= nil then vim.o.diffopt = view.diffopt end
end })
vim.api.nvim_create_autocmd("TabEnter", { group = group, callback = function()
  local view = views[vim.api.nvim_get_current_tabpage()]
  if view ~= nil then view.diffopt, vim.o.diffopt = vim.o.diffopt, DIFFOPT end
end })

return M
