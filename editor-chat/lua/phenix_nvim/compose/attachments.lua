-- What a prompt refers to, above its text like in the transcript: first the
-- pictures, side by side with a title and a small preview, then one line for
-- each quote or place. The titles are what the text calls them.
local image = require("phenix_nvim.image")
local pictures = require("phenix_nvim.pictures")
local reference = require("phenix_nvim.reference")

local M = {}
local namespace = vim.api.nvim_create_namespace("phenix-attachments")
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

local function ensure(view)
  if view.buffer == nil or not vim.api.nvim_buf_is_valid(view.buffer) then
    view.buffer = vim.api.nvim_create_buf(false, true)
    vim.bo[view.buffer].bufhidden = "hide"
    vim.b[view.buffer].phenix_internal = true
  end
  return view.buffer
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

-- Rows for the pictures and for the references. Previews go first if there is
-- not enough room.
local function layout(images, references, room)
  local first = #images > 0 and (image.supported() and 1 + PICTURE_ROWS or 1) or 0
  local second = math.min(#references, MAX_REFERENCES)
  if first + second > room then first = math.min(first, 1) end
  first = math.max(0, math.min(first, room))
  return first, math.max(0, math.min(second, room - first))
end

---How many rows the attachments of this prompt need.
---@param room integer
---@return integer
function M.rows(document, room)
  local images, references = attached(document)
  local first, second = layout(images, references, room)
  return first + second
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
      if waited and document.items[item.id] ~= nil then M.render(document, view.width, view.rows) end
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
    local marker = string.format("[image %d]", item.number)
    -- Cells are not twice as high as wide in every font.
    local columns = previews and math.ceil(columns_of(document, view, item) * 1.15) or 0
    local title = marker .. " " .. (item.name or item.mime_type):gsub("[%c%s]+", " ")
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
---@param rows integer what `M.rows` said
---@return integer buffer
function M.render(document, width, rows)
  local view = store(document)
  local buffer = ensure(view)
  view.width, view.rows, view.titles = width, rows, {}
  local images, references = attached(document)
  local picture_rows, reference_rows = layout(images, references, rows)
  local lines, columns = {}, {}
  if picture_rows > 0 then
    lines[1], columns = title_line(document, view, images, picture_rows > 1)
    for row = 2, picture_rows do lines[row] = "" end
  end
  for index = 1, reference_rows do
    local left = #references - index + 1
    if index == reference_rows and left > 1 then
      lines[#lines + 1] = string.format(" +%d more", left)
    else
      local item = references[index]
      local marker = string.format("[%d]", item.number)
      local line = shorten(" " .. marker .. " " .. reference.label(reference.from_item(item)), width)
      view.titles[item.id] = { row = #lines, first = 1, last = #line, marker = 1 + #marker }
      lines[#lines + 1] = line
    end
  end
  vim.bo[buffer].modifiable = true
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, lines)
  vim.bo[buffer].modifiable = false
  highlight(view)
  for id in pairs(view.sizes) do
    if document.items[id] == nil then view.sizes[id] = nil end
  end
  local keep = {}
  for _, item in ipairs(picture_rows > 1 and images or {}) do
    if columns[item.id] ~= nil then
      keep[item.id] = true
      pictures.show(buffer, item.id, { row = 0, column = columns[item.id], blank = true,
        bytes = item.bytes, mime_type = item.mime_type, max_rows = PICTURE_ROWS, width = width })
    end
  end
  pictures.keep(buffer, keep)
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
