-- What a prompt refers to, in a window above it: first the pictures, side by
-- side with a title and a small preview, then one line for each quote or place.
-- The titles are what the text calls them. Deleting one here deletes its marker.
local image = require("phenix_nvim.image")
local pictures = require("phenix_nvim.pictures")
local reference = require("phenix_nvim.reference")

local M = {}
local namespace = vim.api.nvim_create_namespace("phenix-attachments")
local preview_namespace = vim.api.nvim_create_namespace("phenix-attachments-previews")
-- A thumbnail: the transcript shows the picture larger.
local PICTURE_ROWS = 4
local MAX_REFERENCES = 4
local GAP = 2
local stores = setmetatable({}, { __mode = "k" })

local function store(document)
  local view = stores[document]
  if view == nil then
    view = { sizes = {}, titles = {} }
    stores[document] = view
  end
  return view
end

---@return table[] images
---@return table[] references
local function attached(document)
  local images, references = {}, {}
  for _, item in pairs(document.items) do
    if item.kind == "image" then
      images[#images + 1] = item
    elseif reference.from_item(item) ~= nil then
      references[#references + 1] = item
    end
  end
  for _, items in ipairs({ images, references }) do
    table.sort(items, function(left, right) return (left.number or 0) < (right.number or 0) end)
  end
  return images, references
end

---How many rows the attachments of this prompt need. Further ones scroll, and
---previews go first if there is not enough room.
---@param room integer
---@return integer rows
---@return boolean previews
function M.rows(document, room)
  local images, references = attached(document)
  local rows = (#images > 0 and 1 or 0) + math.min(#references, MAX_REFERENCES)
  local previews = #images > 0 and image.supported() and rows + PICTURE_ROWS <= room
  return math.max(0, math.min(rows + (previews and PICTURE_ROWS or 0), room)), previews
end

-- The size of a picture on screen. Some formats have to be converted first.
local function columns_of(document, view, item)
  local size = view.sizes[item.id]
  if size == nil then
    size = { columns = 0 }
    view.sizes[item.id] = size
    local waited = false
    image.to_png(item, function(_, width, height)
      if width == nil then return end
      size.columns = select(2, pictures.fit_size(width, height, PICTURE_ROWS, view.width or 80))
      if waited and document.items[item.id] ~= nil then M.render(document, view.width, view.previews) end
    end)
    waited = true
  end
  return size.columns
end

local function highlight(view)
  vim.api.nvim_buf_clear_namespace(view.buffer, namespace, 0, -1)
  for id, title in pairs(view.titles) do
    local function mark(last, group, priority)
      vim.api.nvim_buf_set_extmark(view.buffer, namespace, title.row, title.first,
        { end_col = last, hl_group = group, priority = priority })
    end
    mark(title.last, "Comment", 100)
    mark(title.marker, "PhenixReferenceMark", 110)
    if id == view.pointed then mark(title.last, "PhenixReference", 120) end
  end
end

local function shorten(text, width)
  if vim.fn.strdisplaywidth(text) <= width then return text end
  return vim.fn.strcharpart(text, 0, math.max(1, width - 1)) .. "…"
end

-- Long names shrink first, then the last pictures give way to their number.
---@return string line
---@return table<string, integer> columns of the shown pictures
local function title_line(document, view, images, previews)
  local cells, total = {}, 1
  for index, item in ipairs(images) do
    local marker = reference.marker(item)
    -- Cells are not twice as high as wide in every font.
    local columns = previews and math.ceil(columns_of(document, view, item) * 1.15) or 0
    local title = marker .. " " .. reference.label(reference.from_item(item))
    cells[index] = { id = item.id, marker = marker, title = title,
      least = math.max(columns, #marker), wide = math.max(columns, vim.fn.strdisplaywidth(title)) }
    total = total + cells[index].wide + GAP
  end
  local narrow = total - GAP > view.width
  local line, column, shown = " ", 1, {}
  for index, cell in ipairs(cells) do
    local size = narrow and cell.least or cell.wide
    local left = #cells - index
    if index > 1 and column + size + (left > 0 and 6 or 0) > view.width then
      return line .. "+" .. left + 1, shown
    end
    local title = size > #cell.marker + 4 and shorten(cell.title, size) or cell.marker
    view.titles[cell.id] = { row = 0, first = #line, last = #line + #title,
      marker = #line + #cell.marker }
    line = line .. title .. (" "):rep(size - vim.fn.strdisplaywidth(title) + GAP)
    shown[cell.id] = column
    column = column + size + GAP
  end
  return line, shown
end

---@param width integer
---@param previews boolean what `M.rows` said
---@return integer buffer
function M.render(document, width, previews)
  local view = store(document)
  local buffer = M.buffer(document)
  view.width, view.previews, view.titles = width, previews, {}
  local images, references = attached(document)
  local lines, columns = {}, {}
  if #images > 0 then
    lines[1], columns = title_line(document, view, images, previews)
  end
  for _, item in ipairs(references) do
    local marker = reference.marker(item)
    local line = shorten(" " .. marker .. " " .. reference.label(reference.from_item(item)), width)
    view.titles[item.id] = { row = #lines, first = 1, last = #line, marker = 1 + #marker }
    lines[#lines + 1] = line
  end
  vim.bo[buffer].modifiable = true
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, lines)
  vim.bo[buffer].modifiable = false
  highlight(view)
  vim.api.nvim_buf_clear_namespace(buffer, preview_namespace, 0, -1)
  if previews then
    local blank = {}
    for row = 1, PICTURE_ROWS do blank[row] = { { "" } } end
    vim.api.nvim_buf_set_extmark(buffer, preview_namespace, 0, 0, { virt_lines = blank })
  end
  for id in pairs(view.sizes) do
    if document.items[id] == nil then view.sizes[id] = nil end
  end
  local keep = {}
  for _, item in ipairs(previews and images or {}) do
    if columns[item.id] ~= nil then
      keep[item.id] = true
      pictures.show(buffer, item.id, { row = 0, column = columns[item.id], blank = true,
        bytes = item.bytes, mime_type = item.mime_type, max_rows = PICTURE_ROWS, width = width })
    end
  end
  pictures.keep(buffer, keep)
  return buffer
end

---How many attachments the prompt has.
function M.count(document)
  local images, references = attached(document)
  return #images + #references
end

-- The attachments from one position to another one, in their order. Positions
-- are rows from 0 and byte columns.
local function between(view, first, last)
  local ids = {}
  for id, title in pairs(view.titles) do
    local after = title.row > first[1] or title.row == first[1] and title.last > first[2]
    local before = title.row < last[1] or title.row == last[1] and title.first <= last[2]
    if after and before then ids[#ids + 1] = id end
  end
  return ids
end

---The attachment under the cursor of the current window, or the one before it.
---@return string? id
function M.at_cursor(document)
  local cursor = vim.api.nvim_win_get_cursor(0)
  local found, column
  for id, title in pairs(store(document).titles) do
    local distance = cursor[2] - title.first
    if title.row == cursor[1] - 1 and (column == nil or distance >= 0 and (column < 0 or distance < column)) then
      found, column = id, distance
    end
  end
  return found
end

local function selected(document)
  local first, last = vim.fn.getpos("v"), vim.fn.getpos(".")
  if first[2] > last[2] or first[2] == last[2] and first[3] > last[3] then first, last = last, first end
  if vim.fn.mode() == "V" then first[3], last[3] = 1, vim.v.maxcol end
  return between(store(document), { first[2] - 1, first[3] - 1 }, { last[2] - 1, last[3] - 1 })
end

---@class phenix.AttachmentActions
---@field remove fun(ids: string[])
---@field undo fun()
---@field redo fun()
---@field open fun(id: string)
---@field point fun(id?: string)

---The buffer with the attachments of this prompt.
---@param actions? phenix.AttachmentActions for a new buffer
function M.buffer(document, actions)
  local view = store(document)
  if view.buffer ~= nil and vim.api.nvim_buf_is_valid(view.buffer) then
    return view.buffer
  end
  local buffer = vim.api.nvim_create_buf(false, true)
  view.buffer = buffer
  vim.bo[buffer].bufhidden = "hide"
  vim.api.nvim_buf_set_name(buffer, "phenix://attached/" .. buffer)
  vim.bo[buffer].modifiable = false
  vim.b[buffer].phenix_internal = true
  local function map(modes, keys, callback, description)
    for _, key in ipairs(keys) do
      vim.keymap.set(modes, key, callback, { buf = buffer, silent = true, nowait = true, desc = description })
    end
  end
  map("n", { "dd", "x", "D", "<Del>" }, function()
    local id = M.at_cursor(document)
    if id ~= nil then actions.remove({ id }) end
  end, "Remove this attachment from the prompt")
  map("x", { "d", "x", "<Del>" }, function()
    local ids = selected(document)
    vim.api.nvim_feedkeys(vim.keycode("<Esc>"), "nx", false)
    actions.remove(ids)
  end, "Remove these attachments from the prompt")
  map("n", { "u" }, function() actions.undo() end, "Undo the last change of the prompt")
  map("n", { "<C-r>" }, function() actions.redo() end, "Redo the last change of the prompt")
  map("n", { "<CR>", "gd" }, function()
    local id = M.at_cursor(document)
    if id ~= nil then actions.open(id) end
  end, "Go to what this attachment refers to")
  vim.api.nvim_create_autocmd({ "CursorMoved", "WinEnter", "WinLeave" }, {
    buf = buffer,
    callback = function(args)
      actions.point(args.event ~= "WinLeave" and M.at_cursor(document) or nil)
    end,
  })
  return buffer
end

---Highlight the title of this attachment, or of none.
---@param id? string
function M.point_at(document, id)
  local view = store(document)
  if view.pointed ~= id then
    view.pointed = id
    if view.buffer ~= nil and vim.api.nvim_buf_is_valid(view.buffer) then highlight(view) end
  end
end

---Stop drawing, for a prompt that is gone or has no pictures.
function M.clear(document)
  local view = store(document)
  view.sizes, view.titles, view.pointed = {}, {}, nil
  if view.buffer ~= nil and vim.api.nvim_buf_is_valid(view.buffer) then pictures.clear(view.buffer) end
end

return M
