-- What the user noted and has seen of a change, kept until they decide.
local M = {}

---@class phenix.review.Note
---@field text string
---@field about? string what it is about if not code
---@field path? string
---@field side? "old"|"new"
---@field first? integer
---@field last? integer
---@field commit? string
---@field code? string[]

---@class phenix.review.Record
---@field notes phenix.review.Note[]
---@field viewed table<string, boolean> by hash of the hunk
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
  return { notes = value.notes or {}, viewed = value.viewed or {}, sent = value.sent }
end

---@param record phenix.review.Record
function M.write(change, record)
  local path = file(change)
  vim.fn.mkdir(vim.fs.dirname(path), "p")
  local value = { notes = record.notes, sent = record.sent,
    viewed = next(record.viewed) and record.viewed or vim.empty_dict() }
  local handle = assert(io.open(path .. ".new", "w"))
  handle:write(vim.json.encode(value))
  handle:close()
  assert(vim.uv.fs_rename(path .. ".new", path))
end

function M.forget(change)
  vim.uv.fs_unlink(file(change))
end

local function place(note)
  if note.path == nil then return note.about end
  local lines = note.first == note.last and tostring(note.first) or note.first .. "-" .. note.last
  return ("%s:%s"):format(note.path, lines)
end
M.place = place

---All notes as a message to the agent.
---@param notes phenix.review.Note[]
function M.message(intro, notes)
  local parts = { intro }
  for index, note in ipairs(notes) do
    local lines = { ("%d. %s"):format(index, place(note)) }
    if note.path ~= nil then
      lines[1] = ("%s (%scommit %s)"):format(lines[1], note.side == "old" and "removed or replaced by " or "",
        note.commit:sub(1, 12))
      local fence = "```"
      while table.concat(note.code, "\n"):find(fence, 1, true) do fence = fence .. "`" end
      vim.list_extend(lines, { fence })
      vim.list_extend(lines, note.code)
      vim.list_extend(lines, { fence })
    end
    lines[#lines + 1] = note.text
    parts[#parts + 1] = table.concat(lines, "\n")
  end
  return table.concat(parts, "\n\n")
end

return M
