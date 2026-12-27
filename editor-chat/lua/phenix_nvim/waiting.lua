-- A turn that reached a usage limit and goes on by itself when there is usage again.
local alternatives = require("phenix_nvim.alternatives")
local usage = require("phenix_nvim.usage")
local util = require("phenix_nvim.util")

local M = {}

---@param agent? phenix.Agent
function M.waits(agent)
  return agent ~= nil and agent.state == "blocked" and agent.blocked == "usage-limit"
    and agent.retry_at ~= nil
end

---When Phenix tries again: "15:30".
---@param agent phenix.Agent
function M.next_try(agent)
  return usage.reset_text(math.floor(agent.retry_at / 1000), os.time())
end

local CHOICES = {
  { label = "Stop" },
  { label = "Stop, with a summary of the state until now", summary = true, stop = true },
  { label = "Write a summary, and keep waiting", summary = true, stop = false },
}

---Ask how a wait ends. Closing the question changes nothing.
function M.choose(session_id)
  local runtime = require("phenix_nvim.runtime")
  vim.ui.select(CHOICES, {
    prompt = "This chat waits for usage",
    format_item = function(choice) return choice.label end,
  }, function(choice)
    if not choice then return end
    if not M.waits(runtime.agent(session_id)) then
      util.notify("The chat does not wait any more")
    elseif not choice.summary then
      runtime.cancel(session_id)
    else
      runtime.summarize(session_id, choice.stop, function(_, problem)
        if problem then
          -- The client keeps error details to itself, so say what usually helps.
          local lists = alternatives.read() or {}
          local none = #(lists[alternatives.SUMMARY] or {}) == 0
          util.notify("No summary was written. "
            .. (none and "Choose a model for it with :Phenix alternatives summary"
              or "No model from your list for summaries could write one"), vim.log.levels.WARN)
        end
      end)
    end
  end)
end

-- Sessions whose wait the user knows about. A new try interrupts the wait for a
-- moment, and that is not worth another message.
local told = {}

---Tell about a wait that begins, and about a model that takes over.
---@param before? phenix.Agent
---@param agent phenix.Agent
function M.tell(session_id, before, agent)
  if agent.state == "idle" or agent.state == "stored" then told[session_id] = nil end
  local who = agent.parent and agent.name and "Agent " .. agent.name or "This chat"
  if M.waits(agent) and not told[session_id] then
    told[session_id] = true
    util.notify(("%s reached its usage limit. %s waits and tries again at %s. :Phenix cancel shows your choices"):format(
      agent.model or "The model", who, M.next_try(agent)), vim.log.levels.WARN)
  elseif before and agent.instead_of and agent.model ~= before.model then
    util.notify(("%s reached its usage limit. %s goes on with %s"):format(
      agent.instead_of, who, agent.model or "another model"), vim.log.levels.WARN)
  end
end

return M
