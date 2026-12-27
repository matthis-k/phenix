-- What the user noted and has seen of a change, kept until they decide.
local M = {}

---@class phenix.review.Record
---@field notes phenix.review.Note[]
---@field viewed table<string, boolean> by hash of the hunk
---@field guide? table an explanation that the user asked for
---@field review? phenix.review.Remarks what an agent found, if the user asked
---@field declined? string the commit that the user wants no explanation of
---@field sent? string the commit that the user sent back

local function file(change)
  local name = vim.fn.sha256(change.project .. "\0" .. change.branch):sub(1, 32)
  return vim.fs.joinpath(vim.fn.stdpath("state"), "phenix-review", name .. ".json")
end

---@return phenix.review.Record
function M.read(change)
  local handle = io.open(file(change), "r")
  local found, value = false, nil
  if handle ~= nil then
    found, value = pcall(vim.json.decode, handle:read("*a"))
    handle:close()
  end
  if not found or type(value) ~= "table" then value = {} end
  return { notes = value.notes or {}, viewed = value.viewed or {}, sent = value.sent, guide = value.guide,
    review = value.review, declined = value.declined }
end

---@param record phenix.review.Record
function M.write(change, record)
  local path = file(change)
  vim.fn.mkdir(vim.fs.dirname(path), "p")
  local value = { notes = record.notes, sent = record.sent, guide = record.guide, review = record.review,
    declined = record.declined,
    viewed = next(record.viewed) and record.viewed or vim.empty_dict() }
  local handle = assert(io.open(path .. ".new", "w"))
  handle:write(vim.json.encode(value))
  handle:close()
  assert(vim.uv.fs_rename(path .. ".new", path))
end

function M.forget(change)
  vim.uv.fs_unlink(file(change))
end

return M
