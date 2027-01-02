-- What needs the user, most urgent first. Sources say what there is; this
-- module orders it, remembers what the user went to, and tells who shows it.
local M = {}

---@class phenix.QueueItem
---@field key string the same for the same reason, new when it comes up again
---@field rank integer the lower, the more urgent
---@field since integer when it came up, as `os.time()`
---@field title string
---@field reason string
---@field glyph string
---@field highlight string
---@field open fun() takes the user there

---@alias phenix.QueueSource fun(): phenix.QueueItem[]

---@type table<string, phenix.QueueSource>
local sources = {}
local listeners = {}
-- Keys the user went to on this way through the queue.
local visited = {}

---Add to the queue, or replace what `name` added before.
---@param name string
---@param source phenix.QueueSource
function M.register(name, source)
  sources[name] = source
  M.changed()
end

---@param listener fun()
function M.on_change(listener)
  listeners[#listeners + 1] = listener
end

---Sources call this when their items may have changed.
function M.changed()
  for _, listener in ipairs(listeners) do listener() end
end

---@return phenix.QueueItem[]
function M.items()
  local items = {}
  for _, source in pairs(sources) do vim.list_extend(items, source()) end
  table.sort(items, function(a, b)
    if a.rank ~= b.rank then return a.rank < b.rank end
    if a.since ~= b.since then return a.since < b.since end
    return a.key < b.key
  end)
  return items
end

---@param item phenix.QueueItem
function M.open(item)
  visited[item.key] = true
  item.open()
end

---Go to the most urgent item that this way through has not been to. After the
---last one it begins again.
function M.next()
  local items = M.items()
  if #items == 0 then
    visited = {}
    vim.notify("Nothing needs you", vim.log.levels.INFO, { title = "Phenix" })
    return
  end
  for _, item in ipairs(items) do
    if not visited[item.key] then
      M.open(item)
      return
    end
  end
  visited = {}
  M.open(items[1])
end

return M
