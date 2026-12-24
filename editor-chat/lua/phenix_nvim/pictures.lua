-- Pictures between the lines of a buffer. `vim.ui.img` draws at a fixed place
-- of the screen and knows neither windows nor buffers, so this module keeps
-- blank rows free below a line and moves the picture there after each redraw.
local image = require("phenix_nvim.image")

local M = {}
local namespace = vim.api.nvim_create_namespace("phenix-pictures")
local group = vim.api.nvim_create_augroup("phenix-pictures", { clear = true })
-- A part of a picture smaller than this only looks like a defect.
local MIN_ROWS = 3
-- A usual cell in pixels. Only the picture's size on screen depends on it.
local CELL_WIDTH, CELL_HEIGHT = 10, 20

---@class phenix.Picture
---@field mark integer extmark of the line above, which also holds the blank rows
---@field png string
---@field rows integer
---@field shown table<integer, { id: integer, row: integer, col: integer, height: integer }>

---@type table<integer, table<string, phenix.Picture>>
local buffers = {}
local scheduled, forced = false, false

local function hide(picture, win)
  local shown = picture.shown[win]
  if shown ~= nil then
    picture.shown[win] = nil
    image.close(shown.id)
  end
end

local function overlaps(win, area)
  local zindex = vim.api.nvim_win_get_config(win).zindex or 0
  for _, other in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    local config = other ~= win and vim.api.nvim_win_get_config(other) or {}
    if config.relative ~= nil and config.relative ~= "" and not config.hide
      and (config.zindex or 0) > zindex then
      local position = vim.api.nvim_win_get_position(other)
      -- Count the border on every side; one cell too much does no harm.
      local top, left = position[1], position[2]
      if top <= area.row + area.height - 1 and top + config.height + 2 >= area.row
        and left <= area.col + area.width - 1 and left + config.width + 2 >= area.col then
        return true
      end
    end
  end
  local menu = vim.fn.pumvisible() == 1 and vim.fn.pum_getpos() or {}
  return menu.row ~= nil
    and menu.row <= area.row + area.height - 1 and menu.row + menu.height >= area.row
end

-- Where the reserved rows are on the screen now, cut to what the window shows.
local function placement(win, buffer, picture)
  local position = vim.api.nvim_buf_get_extmark_by_id(buffer, namespace, picture.mark, {})
  if #position == 0 then
    return nil
  end
  local info = vim.fn.getwininfo(win)[1]
  -- `winrow` leaves out the row above the prompt's bar, which is a border.
  local border = vim.api.nvim_win_get_config(win).border
  local above = type(border) == "table" and border[2] ~= "" and 1 or 0
  local top = info.winrow + above + info.winbar
  local bottom = top + info.height - 1
  local line = position[1] + 1
  local first, height
  if line >= info.topline then
    local text = vim.api.nvim_buf_get_lines(buffer, position[1], line, false)[1] or ""
    local screen = vim.fn.screenpos(win, line, math.max(#text, 1))
    if screen.row == 0 then
      return nil
    end
    first, height = screen.row + 1, picture.rows
  elseif line == info.topline - 1 then
    local filled = vim.api.nvim_win_call(win, vim.fn.winsaveview).topfill or 0
    first, height = top, math.min(filled, picture.rows)
  else
    return nil
  end
  height = math.min(height, bottom - first + 1)
  if height < math.min(MIN_ROWS, picture.rows) then
    return nil
  end
  local col = info.wincol + info.textoff + picture.column
  local width = math.ceil(picture.columns * height / picture.rows)
  if overlaps(win, { row = first, col = col, height = height, width = width }) then
    return nil
  end
  return { row = first, col = col, height = height }
end

local function same(left, right)
  return left.row == right.row and left.col == right.col and left.height == right.height
end

---Draw, move and remove pictures so that they match the windows.
---@param force? boolean draw again even where nothing seems to have moved
function M.refresh(force)
  local windows = {}
  for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    windows[win] = vim.api.nvim_win_get_buf(win)
  end
  for buffer, pictures in pairs(buffers) do
    if not vim.api.nvim_buf_is_valid(buffer) then
      M.clear(buffer)
    end
    for _, picture in pairs(pictures) do
      for win in pairs(picture.shown) do
        if windows[win] ~= buffer then
          hide(picture, win)
        end
      end
      for win, shown_buffer in pairs(windows) do
        local where = shown_buffer == buffer and picture.png ~= nil
          and placement(win, buffer, picture) or nil
        local shown = picture.shown[win]
        if where == nil then
          hide(picture, win)
        elseif shown == nil then
          local id = image.preview({ bytes = picture.png }, where)
          if id ~= nil then
            picture.shown[win] = vim.tbl_extend("force", where, { id = id })
          end
        elseif force or not same(shown, where) then
          if image.update(shown.id, where) then
            picture.shown[win] = vim.tbl_extend("force", where, { id = shown.id })
          else
            hide(picture, win)
          end
        end
      end
    end
  end
end

local function schedule(force)
  forced = forced or force
  if scheduled or next(buffers) == nil then
    return
  end
  scheduled = true
  vim.schedule(function()
    local again = forced
    scheduled, forced = false, false
    M.refresh(again)
  end)
end

---How large a picture is on the screen: at most its own size.
---@return integer rows
---@return integer columns
function M.fit_size(width, height, max_rows, room)
  local rows = math.max(1, math.min(max_rows, math.ceil(height / CELL_HEIGHT),
    math.floor(room * 0.9 * CELL_WIDTH * height / width / CELL_HEIGHT)))
  return rows, math.ceil(rows * CELL_HEIGHT * width / height / CELL_WIDTH)
end

local function reserve(buffer, picture, row, width)
  picture.fitted = width
  picture.rows, picture.columns = M.fit_size(picture.width, picture.height, picture.max_rows, width)
  local blank = {}
  for index = 1, picture.rows do
    blank[index] = { { "" } }
  end
  picture.mark = vim.api.nvim_buf_set_extmark(buffer, namespace, row, 0, {
    id = picture.mark, virt_lines = not picture.blank and blank or nil, right_gravity = false,
  })
end

---@class phenix.PictureOptions
---@field row integer
---@field column? integer cells from the left edge of the text
---@field blank? boolean whether the buffer has empty lines there already
---@field bytes string
---@field mime_type string
---@field max_rows integer
---@field width integer of the window

---Show a picture below a line. Does nothing where the terminal cannot.
---@param buffer integer
---@param id string
---@param options phenix.PictureOptions
function M.show(buffer, id, options)
  if not image.supported() then
    return
  end
  local picture = buffers[buffer] and buffers[buffer][id]
  if picture ~= nil and picture.bytes == options.bytes then
    picture.column = options.column or 2
    if picture.png ~= nil then
      reserve(buffer, picture, options.row, options.width)
      schedule()
    else
      vim.api.nvim_buf_set_extmark(buffer, namespace, options.row, 0,
        { id = picture.mark, right_gravity = false })
    end
    return
  end
  M.remove(buffer, id)
  picture = { bytes = options.bytes, max_rows = options.max_rows, shown = {},
    column = options.column or 2, blank = options.blank }
  buffers[buffer] = buffers[buffer] or {}
  buffers[buffer][id] = picture
  -- Holds the place until the picture is ready.
  picture.mark = vim.api.nvim_buf_set_extmark(buffer, namespace, options.row, 0, { right_gravity = false })
  image.to_png(options, function(png, width, height)
    if png == nil or (buffers[buffer] or {})[id] ~= picture or not vim.api.nvim_buf_is_valid(buffer) then
      return
    end
    local position = vim.api.nvim_buf_get_extmark_by_id(buffer, namespace, picture.mark, {})
    if #position == 0 then
      return
    end
    picture.png, picture.width, picture.height = png, width, height
    reserve(buffer, picture, position[1], options.width)
    vim.api.nvim_exec_autocmds("User", { pattern = "PhenixPicture", data = { buffer = buffer } })
    schedule()
  end)
end

---Fit the pictures of a buffer to its window after a resize.
function M.fit(buffer, width)
  for _, picture in pairs(buffers[buffer] or {}) do
    if picture.png ~= nil and picture.fitted ~= width then
      local position = vim.api.nvim_buf_get_extmark_by_id(buffer, namespace, picture.mark, {})
      if #position > 0 then
        reserve(buffer, picture, position[1], width)
      end
    end
  end
end

function M.remove(buffer, id)
  local picture = buffers[buffer] and buffers[buffer][id]
  if picture == nil then
    return
  end
  for win in pairs(vim.deepcopy(picture.shown)) do
    hide(picture, win)
  end
  if vim.api.nvim_buf_is_valid(buffer) then
    pcall(vim.api.nvim_buf_del_extmark, buffer, namespace, picture.mark)
  end
  buffers[buffer][id] = nil
  if next(buffers[buffer]) == nil then
    buffers[buffer] = nil
  end
end

---Remove all pictures of a buffer but these.
---@param ids table<string, true>
function M.keep(buffer, ids)
  for id in pairs(vim.tbl_extend("force", {}, buffers[buffer] or {})) do
    if not ids[id] then
      M.remove(buffer, id)
    end
  end
end

---@param buffer integer
---@param prefix? string only pictures whose id starts with it
function M.clear(buffer, prefix)
  for id in pairs(vim.tbl_extend("force", {}, buffers[buffer] or {})) do
    if prefix == nil or vim.startswith(id, prefix) then
      M.remove(buffer, id)
    end
  end
end

-- A redraw can move or cover a picture without any event, for example when a
-- plugin opens a float silently.
vim.api.nvim_set_decoration_provider(namespace, {
  on_end = function()
    schedule()
  end,
})

-- After these the terminal may have moved or lost what it showed.
vim.api.nvim_create_autocmd({ "WinScrolled", "VimResized", "VimResume", "TabEnter" }, {
  group = group,
  callback = function()
    schedule(true)
  end,
})

return M
