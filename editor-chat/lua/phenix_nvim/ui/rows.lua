-- Rows of text with highlight groups, as every list and the transcript draws them.
local M = {}

---A piece of a row and its highlight group.
---@alias phenix.Chunk { [1]: string, [2]?: string }

---@class phenix.Row The chunks from left to right, and:
---@field [integer] phenix.Chunk
---@field right? phenix.Chunk[] stands at the right edge
---@field fill? string highlight group behind the whole row
---@field markdown? boolean colored as Markdown, instead of taken literally
---@field bar? boolean a bar at the left edge, for what belongs to the row above

local function width_of(text)
  return vim.fn.strdisplaywidth(text)
end

---The cells that chunks take.
---@param chunks phenix.Chunk[]?
function M.width(chunks)
  local width = 0
  for _, chunk in ipairs(chunks or {}) do
    width = width + width_of(chunk[1])
  end
  return width
end

function M.truncate(text, width)
  if width_of(text) <= width then
    return text
  end
  local result, used = {}, 1
  for index = 0, vim.fn.strchars(text) - 1 do
    local character = vim.fn.strcharpart(text, index, 1)
    used = used + width_of(character)
    if used > width then
      break
    end
    result[#result + 1] = character
  end
  return table.concat(result) .. "…"
end

---Text of a tool or a model without terminal codes and other control
---characters, so that it cannot change the display.
function M.clean(text)
  text = tostring(text):gsub("\27%[[0-9;?]*%a", ""):gsub("\r\n", "\n"):gsub("\t", "    ")
  return (text:gsub("[%z\1-\9\11-\31\127]", "�"))
end

---The lines of a text in at most `width` cells. Every character stays, so a path
---without spaces is cut into pieces instead of being shortened.
---@return string[]
function M.wrap(text, width)
  width = math.max(1, width)
  local lines = {}
  for _, paragraph in ipairs(vim.split(M.clean(text), "\n", { plain = true })) do
    local line, used = "", 0
    for index = 0, vim.fn.strchars(paragraph) - 1 do
      local character = vim.fn.strcharpart(paragraph, index, 1)
      local cells = width_of(character)
      if used + cells > width then
        local before, after = line:match("^(.* )([^ ]*)$")
        if before and width_of(before) >= width / 2 then
          lines[#lines + 1], line, used = before, after, width_of(after)
        else
          lines[#lines + 1], line, used = line, "", 0
        end
      end
      line, used = line .. character, used + cells
    end
    lines[#lines + 1] = line
  end
  return lines
end

---The first line with words, for a summary.
function M.first_line(text)
  return vim.trim(M.clean(text):match("[^\n]*%S[^\n]*") or "")
end

---The first line of a message, without the signs of Markdown for bold and code.
function M.preview(text)
  return (M.first_line(text):gsub("%*%*", ""):gsub("`", ""))
end

---@class phenix.TextOptions
---@field limit? integer rows to show at most
---@field group? string highlight group of the text
---@field fill? string
---@field markdown? boolean

---The lines of a text as rows. If some are left out, the last row says so.
---@param options? phenix.TextOptions
---@return phenix.Row[]
function M.text(text, options)
  options = options or {}
  local lines = vim.split((M.clean(text):gsub("%s+$", "")), "\n", { plain = true })
  local limit = options.limit or #lines
  if #lines == limit + 1 then
    limit = #lines
  end
  local rows = {}
  for index = 1, math.min(#lines, limit) do
    rows[index] = { { lines[index], options.group }, fill = options.fill, markdown = options.markdown }
  end
  if #lines > limit then
    rows[#rows + 1] = { { ("… %d more lines, 3 shows all"):format(#lines - limit), "PhenixMuted" } }
  end
  return rows
end

---One row in at most `width` cells. The left side gives way to the right one.
---@param row phenix.Row
---@return phenix.Row
function M.fit(row, width)
  local result = vim.tbl_extend("force", {}, row)
  for index in ipairs(row) do
    result[index] = nil
  end
  result.right = nil
  local room = width - M.width(row.right) - (row.right and 2 or 0)
  local used = 0
  for _, chunk in ipairs(row) do
    local text = M.clean(chunk[1]):gsub("\n", " ")
    if used >= room then
      break
    end
    text = M.truncate(text, room - used)
    used = used + width_of(text)
    result[#result + 1] = { text, chunk[2] }
  end
  if row.right then
    result[#result + 1] = { (" "):rep(math.max(1, width - used - M.width(row.right) - 1)) }
    vim.list_extend(result, row.right)
  end
  return result
end

---@param row phenix.Row
---@return string
function M.line(row)
  local parts = {}
  for index, chunk in ipairs(row) do
    parts[index] = chunk[1]
  end
  return table.concat(parts)
end

---Highlight rows that stand in the buffer.
---@param rows phenix.Row[]
function M.highlight(buffer, namespace, first, rows)
  for index, row in ipairs(rows) do
    local at, column = first + index - 1, 0
    if row.fill then
      vim.api.nvim_buf_set_extmark(buffer, namespace, at, 0, { line_hl_group = row.fill, priority = 100 })
    end
    if row.bar then
      vim.api.nvim_buf_set_extmark(buffer, namespace, at, 0, { virt_text = { { " ▎", "PhenixToolMarker" } },
        virt_text_pos = "overlay", virt_text_repeat_linebreak = true, hl_mode = "combine" })
    end
    for _, chunk in ipairs(row) do
      local last = column + #chunk[1]
      if chunk[2] and last > column then
        vim.api.nvim_buf_set_extmark(buffer, namespace, at, column,
          { end_col = last, hl_group = chunk[2], priority = 110 })
      end
      column = last
    end
  end
end

return M
