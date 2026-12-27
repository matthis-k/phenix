local attachments = require("phenix_nvim.compose.attachments")
local files = require("phenix_nvim.compose.files")
local clipboard = require("phenix_nvim.clipboard")
local model = require("phenix_nvim.compose.model")
local reference = require("phenix_nvim.reference")

local M = {}
local namespace = vim.api.nvim_create_namespace("phenix-compose")
local hint_namespace = vim.api.nvim_create_namespace("phenix-compose-hints")
local group = vim.api.nvim_create_augroup("phenix-compose", { clear = true })
local stores = setmetatable({}, { __mode = "k" })
local next_buffer_id = 0

local function valid_window(win)
  return win ~= nil and vim.api.nvim_win_is_valid(win)
end

local function store(document)
  assert(document ~= nil, "Phenix compose document is required")
  local value = stores[document]
  if value == nil then
    value = {
      document = document,
      buffer = nil,
      name = nil,
      markers = {},
      attached_windows = {},
      recreating = true,
    }
    stores[document] = value
  end
  return value
end

local function marker_position(view, item)
  local target = view.buffer
  local extmark = view.markers[item.id]
  if target == nil or extmark == nil or not vim.api.nvim_buf_is_valid(target) then
    return nil
  end
  local position = vim.api.nvim_buf_get_extmark_by_id(target, namespace, extmark, {})
  if type(position) ~= "table" or #position < 2 then
    return nil
  end
  local row, column = position[1], position[2]
  local marker = M.marker(item)
  local ok, text = pcall(vim.api.nvim_buf_get_text, target, row, column, row, column + #marker, {})
  if not ok or table.concat(text, "\n") ~= marker then
    return nil
  end
  return row, column
end

---Match the attachments to the markers that are still in the text. An undone
---deletion brings the marker's extmark back, and with it the attachment.
-- The names behind the markers. They are drawn, not typed.
local function draw_hints(document)
  local view = store(document)
  vim.api.nvim_buf_clear_namespace(view.buffer, hint_namespace, 0, -1)
  for id in pairs(view.markers) do
    local item = model.get(document, id)
    local target = item ~= nil and reference.from_item(item) or nil
    local row, column
    if target ~= nil then row, column = marker_position(view, item) end
    if row ~= nil then
      vim.api.nvim_buf_set_extmark(view.buffer, hint_namespace, row, column + #M.marker(item), {
        virt_text = { { reference.hint(target), "Comment" } }, virt_text_pos = "inline",
        right_gravity = false,
      })
    end
  end
end

function M.reconcile_markers(document)
  local view = store(document)
  local target = view.buffer
  if target == nil or not vim.api.nvim_buf_is_valid(target) then
    return
  end
  local active = {}
  for id in pairs(view.markers) do
    local item = model.get(document, id) or document.parked[id]
    if item ~= nil and marker_position(view, item) ~= nil then
      active[id] = true
    end
  end
  model.reconcile(document, active)
end

---The column behind an attachment's marker.
function M.end_of(document, id)
  local item = model.get(document, id)
  local row, column
  if item ~= nil then row, column = marker_position(store(document), item) end
  return row ~= nil and column + #M.marker(item) or nil
end

---What the marker under the cursor stands for. While typing, the cursor is
---between two characters and only counts inside of a marker.
---@return table? item
function M.item_at_cursor(document)
  local view = store(document)
  local cursor = vim.api.nvim_win_get_cursor(0)
  local typing = vim.api.nvim_get_mode().mode:sub(1, 1) == "i"
  for id in pairs(view.markers) do
    local item = model.get(document, id)
    local row, column
    if item ~= nil then row, column = marker_position(view, item) end
    if row == cursor[1] - 1 and cursor[2] >= column + (typing and 1 or 0)
      and cursor[2] < column + #M.marker(item) then
      return item
    end
  end
  return nil
end

---@return phenix.Reference[]
function M.references(document)
  local result = {}
  for _, item in pairs(document.items) do
    local target = item.number ~= nil and reference.from_item(item) or nil
    if target ~= nil then
      result[#result + 1] = target
    end
  end
  table.sort(result, function(left, right) return left.number < right.number end)
  return result
end

---Tell `callback` which references the draft has, now and after each change of
---the draft.
---@param callback fun(references: phenix.Reference[])
function M.on_references(document, callback)
  store(document).on_references = callback
  callback(M.references(document))
end

local function report_references(document)
  draw_hints(document)
  local callback = store(document).on_references
  if callback ~= nil then
    callback(M.references(document))
  end
end

---Tell `callback` which reference the cursor is on, if any.
---@param callback fun(target?: phenix.Reference)
function M.on_point(document, callback)
  store(document).on_point = callback
end

---Show which attachment is meant, here and in the transcript.
---@param id? string
function M.point(document, id)
  local item = id ~= nil and model.get(document, id) or nil
  attachments.point_at(document, item ~= nil and id or nil)
  local callback = store(document).on_point
  if callback ~= nil then
    callback(item ~= nil and reference.from_item(item) or nil)
  end
end

local function report_point(document)
  if vim.api.nvim_get_current_buf() == store(document).buffer then
    local item = M.item_at_cursor(document)
    M.point(document, item ~= nil and item.id or nil)
  elseif vim.api.nvim_get_current_buf() ~= M.attachments(document) then
    M.point(document, nil)
  end
end

-- After any change of the text.
local function changed(document)
  model.touch(document)
  M.reconcile_markers(document)
  report_references(document)
  vim.bo[store(document).buffer].modified = false
end

---Delete the markers of these attachments, and with them the attachments.
---@param ids string[]
function M.remove(document, ids)
  local view = store(document)
  -- One step to undo, also when it is done from another window.
  vim.api.nvim_buf_call(view.buffer, function() vim.cmd("let &undolevels = &undolevels") end)
  for _, id in ipairs(ids) do
    local item = model.get(document, id)
    local row, column
    if item ~= nil then row, column = marker_position(view, item) end
    if row ~= nil then
      local line = vim.api.nvim_buf_get_lines(view.buffer, row, row + 1, false)[1]
      local last = column + #M.marker(item)
      -- The space that was put behind it goes along.
      if line:sub(last + 1, last + 1) == " " then last = last + 1 end
      vim.api.nvim_buf_set_text(view.buffer, row, column, row, last, {})
    end
  end
  changed(document)
end

---The buffer with what is attached. It works on the text of the prompt.
function M.attachments(document)
  local function history(command)
    return function()
      vim.api.nvim_buf_call(M.ensure(document), function() vim.cmd("silent! " .. command) end)
      changed(document)
    end
  end
  return attachments.buffer(document, {
    remove = function(ids) M.remove(document, ids) end,
    undo = history("undo"),
    redo = history("redo"),
    open = function(id) require("phenix_nvim.actions").follow_item(model.get(document, id)) end,
    point = function(id) M.point(document, id) end,
  })
end

local function native_paste(key)
  local count = vim.v.count > 0 and tostring(vim.v.count) or ""
  local register = vim.v.register
  local register_prefix = register ~= nil and register ~= '"' and ('"' .. register) or ""
  vim.cmd.normal({ bang = true, args = { count .. register_prefix .. key } })
end

local function paste(document, key)
  if clipboard.register_uses_system_clipboard(vim.v.register) then
    local attached = require("phenix_nvim.actions").attach_image("clipboard",
      { quiet = true, document = document, before = key == "P" })
    if attached ~= nil then
      return
    end
  end
  native_paste(key)
end

local function buffer_name()
  next_buffer_id = next_buffer_id + 1
  if next_buffer_id == 1 then
    return "phenix://compose"
  end
  return "phenix://compose/" .. tostring(next_buffer_id)
end

function M.ensure(document)
  local view = store(document)
  if view.buffer ~= nil and vim.api.nvim_buf_is_valid(view.buffer) then
    return view.buffer
  end

  local target = vim.api.nvim_create_buf(false, true)
  view.buffer = target
  view.markers = {}
  view.attached_windows = {}
  vim.bo[target].buflisted = false
  vim.bo[target].buftype = "acwrite"
  vim.bo[target].bufhidden = "hide"
  vim.bo[target].swapfile = false
  vim.bo[target].filetype = "markdown"
  vim.b[target].phenix_internal = true
  vim.b[target].phenix_role = "compose"
  view.name = view.name or buffer_name()
  vim.api.nvim_buf_set_name(target, view.name)

  files.setup(document, target)
  vim.keymap.set("n", "<CR>", function()
    require("phenix_nvim.actions").send({ document = document })
  end, {
    buf = target,
    desc = "Send Phenix prompt",
    silent = true,
  })
  vim.keymap.set("n", "gd", function()
    require("phenix_nvim.actions").follow_marker(document)
  end, {
    buf = target,
    desc = "Show what the reference under the cursor points to",
    silent = true,
  })
  vim.keymap.set("n", "p", function()
    paste(document, "p")
  end, {
    buf = target,
    desc = "Paste text or clipboard image",
    silent = true,
  })
  vim.keymap.set("n", "P", function()
    paste(document, "P")
  end, {
    buf = target,
    desc = "Paste text or clipboard image before cursor",
    silent = true,
  })
  vim.api.nvim_create_autocmd("BufWriteCmd", {
    buf = target,
    callback = function()
      require("phenix_nvim.actions").send({ document = document })
    end,
  })
  vim.api.nvim_create_autocmd({ "TextChanged", "TextChangedI", "TextChangedP" }, {
    buf = target,
    callback = function()
      if view.buffer ~= target then
        return
      end
      changed(document)
    end,
  })
  vim.api.nvim_create_autocmd({ "CursorMoved", "CursorMovedI", "InsertEnter", "InsertLeave",
    "WinEnter", "WinLeave" }, {
    buf = target,
    -- The mode and the window change only after some of these events.
    callback = vim.schedule_wrap(function()
      if view.buffer == target and vim.api.nvim_buf_is_valid(target) then
        report_point(document)
      end
    end),
  })
  vim.api.nvim_create_autocmd("QuitPre", {
    buf = target,
    callback = function()
      if vim.api.nvim_buf_is_valid(target) then
        vim.bo[target].modified = false
      end
    end,
  })
  vim.api.nvim_create_autocmd("BufWipeout", {
    buf = target,
    callback = function()
      if view.buffer ~= target then
        return
      end
      attachments.clear(document)
      view.markers = {}
      view.attached_windows = {}
      model.clear(document)
      view.buffer = nil
      if view.recreating then
        vim.schedule(function()
          if view.buffer == nil and view.recreating then
            M.ensure(document)
          end
        end)
      end
    end,
  })
  return target
end

---True without text and attachments.
function M.is_empty(document)
  local view = store(document)
  if next(document.items) ~= nil then
    return false
  end
  return view.buffer == nil or not vim.api.nvim_buf_is_valid(view.buffer)
    or table.concat(vim.api.nvim_buf_get_lines(view.buffer, 0, -1, false)):match("%S") == nil
end

function M.attach_window(document, win)
  local view = store(document)
  local target = M.ensure(document)
  if not valid_window(win) or vim.api.nvim_win_get_buf(win) ~= target then
    return
  end
  view.attached_windows[win] = true
  vim.wo[win].wrap = true
  vim.wo[win].linebreak = true
  vim.wo[win].breakindent = true
  vim.wo[win].number = false
  vim.wo[win].relativenumber = false
  vim.wo[win].signcolumn = "no"
  vim.wo[win].foldcolumn = "0"
  -- The bar above begins one cell in, and Neovim can't put a title further left.
  vim.wo[win].statuscolumn = " "
  vim.wo[win].winfixheight = true
  -- Markdown would hide the brackets of a marker.
  vim.wo[win].conceallevel = 0
end

function M.detach_window(win)
  for document, view in pairs(stores) do
    if win == nil or view.attached_windows[win] ~= nil then
      if win == nil then
        view.attached_windows = {}
      else
        view.attached_windows[win] = nil
      end
    end
  end
end

function M.document_for_buffer(target)
  for document, view in pairs(stores) do
    if view.buffer == target then
      return document
    end
  end
  return nil
end

M.marker = reference.marker

-- Numbers count on through the whole session, so that `[2]` means one thing in it.
local function next_number(document, item)
  local last = document.last_reference or 0
  for _, other in pairs(document.items) do
    if other ~= item then
      last = math.max(last, other.number or 0)
    end
  end
  document.last_reference = last + 1
  return document.last_reference
end

local function mark(document, item, row, column)
  local view = store(document)
  local marker = M.marker(item)
  view.markers[item.id] = vim.api.nvim_buf_set_extmark(view.buffer, namespace, row, column, {
    end_row = row,
    end_col = column + #marker,
    hl_group = "PhenixReferenceMark",
    right_gravity = false,
  })
end

---Put an attachment's marker at the cursor. With `spaced` it goes behind the
---character under the cursor, like `p`, and stands apart from other words.
---@param options? { spaced?: boolean }
function M.insert(document, item, win, options)
  local view = store(document)
  local target = M.ensure(document)
  if not valid_window(win) or vim.api.nvim_win_get_buf(win) ~= target then
    for attached in pairs(view.attached_windows) do
      if valid_window(attached) and vim.api.nvim_win_get_buf(attached) == target then
        win = attached
        break
      end
    end
  end
  if not valid_window(win) then
    return nil, "compose buffer is not visible"
  end
  local cursor = vim.api.nvim_win_get_cursor(win)
  local row = cursor[1] - 1
  local column = cursor[2]
  item.number = item.number or next_number(document, item)
  local marker = M.marker(item)
  local before, after = "", ""
  if options ~= nil and options.spaced then
    local line = vim.api.nvim_buf_get_lines(target, row, row + 1, false)[1] or ""
    local under = vim.api.nvim_get_current_win() == win and M.item_at_cursor(document) or nil
    if under ~= nil then
      -- Not into the middle of another marker.
      column = M.end_of(document, under.id)
    elseif column < #line and vim.fn.mode():sub(1, 1) ~= "i" then
      column = column + 1 + vim.str_utf_end(line, column + 1)
    end
    before = line:sub(1, column):find("%S$") and " " or ""
    after = line:sub(column + 1, column + 1) ~= " " and " " or ""
  end
  vim.api.nvim_buf_set_text(target, row, column, row, column, { before .. marker .. after })
  column = column + #before
  mark(document, item, row, column)
  model.touch(document)
  vim.api.nvim_win_set_cursor(win, { row + 1, column + #marker + #after })
  report_references(document)
  return true
end

local function append_text(result, lines)
  local text = table.concat(lines, "\n")
  if text ~= "" then
    table.insert(result, { kind = "text", text = text })
  end
end

function M.serialize(document)
  local view = store(document)
  local target = M.ensure(document)
  M.reconcile_markers(document)

  local attachments = {}
  local active = {}
  for id in pairs(view.markers) do
    local item = model.get(document, id)
    if item ~= nil then
      local row, column = marker_position(view, item)
      if row ~= nil then
        table.insert(attachments, {
          id = id,
          item = item,
          row = row,
          column = column,
          end_column = column + #M.marker(item),
        })
      end
    end
  end
  table.sort(attachments, function(left, right)
    if left.row == right.row then
      return left.column < right.column
    end
    return left.row < right.row
  end)

  local result = {}
  local row, column = 0, 0
  for _, attachment in ipairs(attachments) do
    append_text(result, vim.api.nvim_buf_get_text(
      target,
      row,
      column,
      attachment.row,
      attachment.column,
      {}
    ))
    table.insert(result, vim.deepcopy(attachment.item))
    active[attachment.id] = true
    row = attachment.row
    column = attachment.end_column
  end

  local line_count = vim.api.nvim_buf_line_count(target)
  local last_row = math.max(line_count - 1, 0)
  local last_line = vim.api.nvim_buf_get_lines(target, last_row, last_row + 1, false)[1] or ""
  append_text(result, vim.api.nvim_buf_get_text(target, row, column, last_row, #last_line, {}))

  model.reconcile(document, active)
  return result
end

function M.clear(document)
  local view = store(document)
  local target = M.ensure(document)
  attachments.clear(document)
  view.markers = {}
  vim.api.nvim_buf_clear_namespace(target, namespace, 0, -1)
  vim.api.nvim_buf_set_lines(target, 0, -1, false, { "" })
  model.clear(document)
  report_references(document)
  vim.bo[target].modified = false
end

---Empty the prompt and return what it held, for `M.put`.
function M.take(document)
  local view = store(document)
  local target = M.ensure(document)
  local saved = { lines = vim.api.nvim_buf_get_lines(target, 0, -1, false), items = {} }
  for id in pairs(view.markers) do
    local item = model.get(document, id)
    local row, column
    if item ~= nil then row, column = marker_position(view, item) end
    if row ~= nil then
      table.insert(saved.items, { item = item, row = row, column = column })
    end
  end
  M.clear(document)
  return saved
end

function M.put(document, saved)
  local target = M.ensure(document)
  vim.api.nvim_buf_set_lines(target, 0, -1, false, saved.lines)
  for _, entry in ipairs(saved.items) do
    document.items[entry.item.id] = entry.item
    mark(document, entry.item, entry.row, entry.column)
  end
  model.touch(document)
  report_references(document)
end

vim.api.nvim_create_autocmd("WinClosed", {
  group = group,
  callback = function(args)
    local win = tonumber(args.match)
    if win ~= nil then
      M.detach_window(win)
    end
  end,
})

return M
