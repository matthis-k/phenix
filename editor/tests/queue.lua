-- What gets into the queue, and in which order one key goes through it.
local queue = require("phenix.queue")
local sessions = require("phenix.queue.sessions")
local runtime = require("phenix_nvim.runtime")

-- This file runs before VimEnter.
vim.api.nvim_exec_autocmds("VimEnter", { group = "phenix-queue" })
-- The packaged agent must not add sessions of its own.
runtime.disconnect()
local agents = runtime.agents()

local function agent(id, value)
  agents[id] = vim.tbl_extend("force", { asking = false, queued = 0 }, value)
  sessions.track()
end

local function reasons()
  sessions.update()
  return vim.tbl_map(function(item) return item.reason end, queue.items())
end

assert(vim.deep_equal(reasons(), {}), "a new editor needs nobody")

agent("old", { state = "idle", last = "failed", problem = "long ago" })
assert(vim.deep_equal(reasons(), {}), "what ended before the editor listened is no news")

-- Both changes of a short turn come before the queue looks.
agent("done", { state = "running" })
agent("done", { state = "idle", last = "complete" })
agent("broken", { state = "running" })
agent("broken", { state = "idle", last = "failed", problem = "no network" })
agent("stopped", { state = "running" })
agent("stopped", { state = "idle", last = "stopped" })
agent("worker", { state = "running", parent = "done", name = "helper" })
agent("worker", { state = "idle", last = "complete", parent = "done", name = "helper" })
assert(vim.deep_equal(reasons(), { "no network", "finished" }), vim.inspect(reasons()))

agent("worker", { state = "blocked", blocked = "usage-limit", parent = "done" })
agent("asks", { state = "running", asking = true })
local found = reasons()
assert(found[1] == "waits for your approval", vim.inspect(found))
assert(found[2]:find("^usage limit reached · for "), vim.inspect(found))
assert(#found == 4)

-- One key visits each entry once, a new one next, and then begins again.
local went = {}
local function entry(key, rank)
  return { key = key, rank = rank, since = 0, title = key, reason = "", glyph = "", highlight = "Normal",
    open = function() went[#went + 1] = key end }
end
for id in pairs(agents) do agents[id] = nil end
sessions.update()
local items = { entry("b", 20), entry("a", 10) }
queue.register("test", function() return vim.deepcopy(items) end)
queue.next()
queue.next()
items[3] = entry("urgent", 1)
queue.next()
queue.next()
assert(table.concat(went, " ") == "a b urgent urgent", table.concat(went, " "))
queue.register("test", function() return {} end)

print("phenix-queue checks passed")
