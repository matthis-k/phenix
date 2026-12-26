local runtime = require("phenix_nvim.runtime")

local M = {}

function M.get()
  return runtime.status()
end

local shown, listening = "", false

---The sessions that work for others, for a status line. Empty if none does. The
---status line is drawn again when this changes.
---@return string such as "◌ 2 agents"
function M.agents()
  if not listening then
    listening = true
    runtime.on_event(function(kind)
      local before = shown
      if kind == "status" and M.agents() ~= before then
        vim.schedule(function() vim.cmd.redrawstatus() end)
      end
    end)
  end
  local count = require("phenix_nvim.agents").working()
  shown = count > 0 and ("◌ %d %s"):format(count, count == 1 and "agent" or "agents") or ""
  return shown
end

return M
