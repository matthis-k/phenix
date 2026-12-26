-- A hunk with what was before on the left and what is there now on the right. Both
-- are in the text of one line, so that the page stays one page. A line that is too
-- long for its side goes on in the next one: nothing hides beyond an edge.
local M = {}

---@class phenix.review.Cell a line of code, or a part of it, on one side
---@field number integer
---@field sign "+"|"-"|" "
---@field source string the whole line
---@field from integer first byte in the source
---@field to integer
---@field text string how the page shows it
---@field at integer where the text begins in the line of the page
---@field map? integer[] by byte in the source: byte in the text of the whole line

-- Columns of code that each side needs at least.
local LEAST = 50
local TAB = 4

---Whether the window has room for two sides.
---@param code integer columns for code if there is only one side
function M.fit(code, digits) return M.width(code, digits) >= LEAST end

---Columns of code on each side. Between them are a line, the mark of a comment,
---the number and the sign.
function M.width(code, digits) return math.floor((code - digits - 5) / 2) end

-- Which lines of a changed block belong side by side. Every line is in the result
-- once, whatever the comparison says.
local function match(removed, added, put)
  local old, new = 1, 1
  local function both(count_old, count_new)
    for index = 1, math.max(count_old, count_new) do
      put(index <= count_old and removed[old] or nil, index <= count_new and added[new] or nil)
      old = old + (index <= count_old and 1 or 0)
      new = new + (index <= count_new and 1 or 0)
    end
  end
  if #removed > 0 and #added > 0 then
    local function text(lines)
      return table.concat(vim.tbl_map(function(line) return line.text end, lines), "\n") .. "\n"
    end
    for _, block in ipairs(vim.text.diff(text(removed), text(added), { result_type = "indices", linematch = 60 })) do
      local first_old, count_old, first_new, count_new = unpack(block)
      -- Without lines on a side, Git names the line before.
      both(first_old + (count_old == 0 and 1 or 0) - old, first_new + (count_new == 0 and 1 or 0) - new)
      both(count_old, count_new)
    end
  end
  both(#removed - old + 1, #added - new + 1)
end

---@param lines { text: string, sign: string, old?: integer, new?: integer }[] the code of a hunk
---@return { old?: table, new?: table }[]
function M.align(lines)
  local rows, removed, added = {}, {}, {}
  local function put(old, new) rows[#rows + 1] = { old = old, new = new } end
  for _, line in ipairs(lines) do
    if line.sign == "-" then
      removed[#removed + 1] = line
    elseif line.sign == "+" then
      added[#added + 1] = line
    else
      match(removed, added, put)
      removed, added = {}, {}
      put(line, line)
    end
  end
  match(removed, added, put)
  return rows
end

---Cut a line into parts that fit. Tabs and spaces at the end become visible here,
---because 'listchars' knows only the end of the whole line.
---@return phenix.review.Cell[]
function M.cut(line, side, width)
  local source = line.text
  local function cell(from, to, text, map)
    return { number = line[side], sign = line.sign, source = source, from = from, to = to, text = text, map = map, at = 0 }
  end
  local ends = #source:match("^(.-) *$")
  local cells = {}
  if ends == #source and not source:find("[^\32-\126]") then
    for from = 0, math.max(0, #source - 1), width do
      local text = source:sub(from + 1, from + width)
      cells[#cells + 1] = cell(from, from + #text, text)
    end
    return cells
  end
  local map, shown, from, start = {}, "", 0, 0
  local byte, total, column, used = 0, 0, 0, 0
  for _, char in ipairs(vim.fn.split(source, "\\zs")) do
    local text = char
    if char == "\t" then
      text = "→" .. (" "):rep(TAB - 1 - column % TAB)
    elseif char == " " and byte >= ends then
      text = "·"
    end
    local columns = vim.fn.strdisplaywidth(text)
    if used + columns > width and shown ~= "" then
      cells[#cells + 1] = cell(from, byte, shown, map)
      shown, from, start, used = "", byte, total, 0
    end
    for index = byte, byte + #char - 1 do map[index] = total end
    shown, byte, total = shown .. text, byte + #char, total + #text
    column, used = column + columns, used + columns
  end
  map[byte] = total
  cells[#cells + 1] = cell(from, byte, shown, map)
  return cells
end

---Where a part of the source is in the line of the page, if it is there.
---@param cell phenix.review.Cell
---@return integer? first, integer? last
function M.place(cell, first, last)
  first, last = math.max(first, cell.from), math.min(last, cell.to)
  if first >= last then return end
  if cell.map == nil then return cell.at + first - cell.from, cell.at + last - cell.from end
  local start = cell.map[cell.from]
  return cell.at + cell.map[first] - start, cell.at + cell.map[last] - start
end

return M
