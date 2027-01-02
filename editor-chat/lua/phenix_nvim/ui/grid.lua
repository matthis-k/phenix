-- Aligned columns without lines between them.
local rows = require("phenix_nvim.ui.rows")

local M = {}
local GAP = "   "

---@alias phenix.Cell phenix.Chunk[]

---@class phenix.Grid
---@field widths integer[] by column
local Grid = {}
Grid.__index = Grid

function M.new() return setmetatable({ widths = {} }, Grid) end

---Make room for these cells.
---@param cells phenix.Cell[]
function Grid:measure(cells)
  for column, cell in ipairs(cells) do
    self.widths[column] = math.max(self.widths[column] or 0, rows.width(cell))
  end
end

---A row with the cells in their columns. The last column is not padded.
---@param lead phenix.Chunk stands before the first column
---@param cells phenix.Cell[]
---@return phenix.Row
function Grid:row(lead, cells)
  local row = { lead }
  for column, cell in ipairs(cells) do
    if column > 1 then row[#row + 1] = { GAP } end
    vim.list_extend(row, cell)
    if column < #cells then
      row[#row + 1] = { (" "):rep(math.max(0, self.widths[column] - rows.width(cell))) }
    end
  end
  return row
end

return M
