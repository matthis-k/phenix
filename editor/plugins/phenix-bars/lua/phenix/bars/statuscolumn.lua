local ffi = require("ffi")

local M = {}

---@class PhenixBarsSignColumnConfig
---@field width integer
---@field filter? fun(namespace: string, mark: table): boolean

---@type table<string, PhenixBarsSignColumnConfig>
local columns = {}
local cache = {}

local function normalize_window(win)
  return type(win) == "string" and tonumber(win) or win
end

local function supported_window(win)
  return type(win) == "number"
    and vim.api.nvim_win_is_valid(win)
    and vim.api.nvim_win_get_config(win).relative == ""
end

-- Vimscript cannot tell adjacent open folds apart; Neovim's own fold lookup can.
ffi.cdef([[
  typedef struct { int type; char *msg; } PhenixError;
  typedef struct { int start; int level; int low_level; int lines; } PhenixFoldInfo;
  void *phenix_find_window(int handle, PhenixError *err) asm("find_window_by_handle");
  PhenixFoldInfo phenix_fold_info(void *win, int lnum) asm("fold_info");
]])

---@class PhenixBarsFold
---@field start integer First line of the innermost fold; 0 outside folds.
---@field level integer
---@field low_level integer Lowest level of the folds that start on the line.
---@field lines integer Length of a closed fold; 0 when open.

---@param lnum integer
---@param win? integer|string
---@return PhenixBarsFold?
function M.fold_info(lnum, win)
  local target = normalize_window(win) or vim.api.nvim_get_current_win()
  if not supported_window(target)
    or lnum < 1
    or lnum > vim.api.nvim_buf_line_count(vim.api.nvim_win_get_buf(target))
  then
    return nil
  end
  local handle = ffi.C.phenix_find_window(target, ffi.new("PhenixError", { type = -1 }))
  return handle ~= nil and ffi.C.phenix_fold_info(handle, lnum) or nil
end

--- Whether `lnum` belongs to the innermost fold around the cursor.
---@param lnum integer
---@param win integer
---@return boolean
local function in_cursor_fold(lnum, win)
  local cursor = vim.api.nvim_win_get_cursor(win)[1]
  local fold = M.fold_info(cursor, win)
  if not fold or fold.level == 0 or lnum < fold.start then
    return false
  end
  if fold.lines > 0 then
    return lnum < fold.start + fold.lines
  end
  for line = cursor + 1, lnum do
    local info = M.fold_info(line, win)
    if not info or info.level < fold.level or (info.start == line and info.low_level <= fold.level) then
      return false
    end
  end
  return true
end

local function assign_sign_columns(snapshot)
  snapshot.sign_columns = {}
  for name, definition in pairs(columns) do
    local assigned = {}
    local empty = true
    for lnum = snapshot.first_line, snapshot.last_line do
      local best = nil
      for _, mark in ipairs(snapshot.lines[lnum] or {}) do
        local namespace = snapshot.namespaces[mark.details.ns_id] or ""
        if (not definition.filter or definition.filter(namespace, mark)) and mark.details.sign_text then
          local priority = mark.details.priority or 0
          local best_priority = best and (best.details.priority or 0) or -1
          if not best
            or priority > best_priority
            or (priority == best_priority and mark.details.ns_id < best.details.ns_id)
          then
            best = mark
          end
        end
      end
      assigned[lnum] = best
      empty = empty and best == nil
    end
    snapshot.sign_columns[name] = {
      assigned = assigned,
      empty = empty,
      width = definition.width,
    }
  end
end

local function snapshot_window(win)
  if not supported_window(win) then
    cache[win] = nil
    return nil
  end

  local buf = vim.api.nvim_win_get_buf(win)
  local snapshot = {
    win = win,
    buf = buf,
    lines = {},
    first_line = vim.fn.line("w0", win),
    last_line = vim.fn.line("w$", win),
    namespaces = {},
  }

  local wo = vim.wo[win]
  if wo.relativenumber and not wo.number then
    snapshot.numberwidth = math.max(3, wo.numberwidth)
  elseif wo.number then
    snapshot.numberwidth = math.max(wo.numberwidth, #tostring(vim.api.nvim_buf_line_count(buf)) + 1)
  else
    snapshot.numberwidth = 0
  end

  for namespace, id in pairs(vim.api.nvim_get_namespaces()) do
    snapshot.namespaces[id] = namespace
  end

  local marks = vim.api.nvim_buf_get_extmarks(
    buf,
    -1,
    { snapshot.first_line - 1, 0 },
    { snapshot.last_line - 1, -1 },
    { details = true, type = "sign" }
  )
  for _, mark in ipairs(marks) do
    local lnum = mark[2] + 1
    snapshot.lines[lnum] = snapshot.lines[lnum] or {}
    snapshot.lines[lnum][#snapshot.lines[lnum] + 1] = {
      id = mark[1],
      row = mark[2],
      col = mark[3],
      details = mark[4],
    }
  end

  assign_sign_columns(snapshot)
  cache[win] = snapshot
  return snapshot
end

---@param name string
---@param definition PhenixBarsSignColumnConfig
function M.configure_sign_column(name, definition)
  vim.validate("name", name, "string")
  vim.validate("definition", definition, "table")
  vim.validate("definition.width", definition.width, "number")
  if definition.filter ~= nil then
    vim.validate("definition.filter", definition.filter, "function")
  end
  columns[name] = {
    width = math.max(0, math.floor(definition.width)),
    filter = definition.filter,
  }
  M.invalidate()
end

---@param name string
function M.remove_sign_column(name)
  columns[name] = nil
  M.invalidate()
end

---@param win? integer|string
function M.invalidate(win)
  win = normalize_window(win)
  if win then
    cache[win] = nil
  else
    cache = {}
  end
end

---@param win? integer|string
function M.refresh(win)
  win = normalize_window(win)
  if win then
    snapshot_window(win)
    return
  end
  cache = {}
  for _, candidate in ipairs(vim.api.nvim_list_wins()) do
    if supported_window(candidate) then
      snapshot_window(candidate)
    end
  end
end

---@param win integer|string
---@return table|nil
function M.get(win)
  win = normalize_window(win)
  if not supported_window(win) then
    return nil
  end
  local snapshot = cache[win] or snapshot_window(win)
  return snapshot
end

---@param name string
---@param opts? table
---@return PhenixBarsPart
function M.sign_part(name, opts)
  opts = opts or {}
  return {
    name = name,
    enabled = function()
      local snapshot = M.get(vim.g.statusline_winid)
      local column = snapshot and snapshot.sign_columns[name]
      return not (opts.auto_hide and column and column.empty)
    end,
    text = function()
      local snapshot = M.get(vim.g.statusline_winid)
      local column = snapshot and snapshot.sign_columns[name]
      if not column then
        return ""
      end
      local mark = column.assigned[vim.v.lnum]
      if not mark then
        return string.rep(" ", column.width)
      end
      return vim.fn.strcharpart(mark.details.sign_text, 0, column.width)
    end,
    hl = function()
      local snapshot = M.get(vim.g.statusline_winid)
      local column = snapshot and snapshot.sign_columns[name]
      local mark = column and column.assigned[vim.v.lnum]
      return mark and mark.details.sign_hl_group or opts.hl or ""
    end,
  }
end

---@param opts? table
---@return PhenixBarsPart
function M.number_part(opts)
  opts = opts or {}
  return {
    name = opts.name or "number",
    on_click = opts.on_click,
    text = function()
      local win = normalize_window(vim.g.statusline_winid)
      local snapshot = M.get(win)
      local width = snapshot and snapshot.numberwidth or 0
      if vim.v.virtnum ~= 0 or width == 0 then
        return string.rep(" ", width)
      end
      local wo = vim.wo[win]
      local number = nil
      if wo.number and wo.relativenumber then
        number = vim.v.relnum == 0 and vim.v.lnum or vim.v.relnum
      elseif wo.number then
        number = vim.v.lnum
      elseif wo.relativenumber then
        number = vim.v.relnum
      end
      if number == nil then
        return string.rep(" ", width)
      end
      local flag = vim.v.relnum == 0 and "-" or ""
      return string.format("%" .. flag .. width .. "d", number)
    end,
    hl = function()
      local win = normalize_window(vim.g.statusline_winid)
      if supported_window(win) and vim.v.relnum == 0 and vim.wo[win].relativenumber then
        return opts.current_hl or opts.hl or ""
      end
      return opts.hl or ""
    end,
  }
end

--- A caret where a fold starts, and the cursor's fold highlighted.
---@param opts? table
---@return PhenixBarsPart
function M.fold_part(opts)
  opts = opts or {}
  return {
    name = opts.name or "fold",
    on_click = opts.on_click,
    enabled = function()
      local win = normalize_window(vim.g.statusline_winid)
      return supported_window(win) and vim.wo[win].foldcolumn ~= "0"
    end,
    text = function()
      local lnum = vim.v.lnum
      local fold = vim.v.virtnum == 0 and M.fold_info(lnum, vim.g.statusline_winid)
      if not fold or fold.level == 0 or fold.start ~= lnum then
        return " "
      end
      local fillchars = vim.opt.fillchars:get()
      return fold.lines > 0 and (fillchars.foldclose or "+") or (fillchars.foldopen or "-")
    end,
    hl = function()
      local win = normalize_window(vim.g.statusline_winid)
      if supported_window(win) and in_cursor_fold(vim.v.lnum, win) then
        return opts.current_hl or opts.hl or ""
      end
      return opts.hl or ""
    end,
  }
end

return M
