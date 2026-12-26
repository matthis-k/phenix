-- The colors of the transcript. Backgrounds are mixtures of colors that the
-- colorscheme has, so they fit light and dark ones.
local M = {}

-- Groups that a colorscheme tells apart, for the names of the agents.
local NAMES = { "Function", "Constant", "Type", "Statement", "String", "Identifier" }

---The color of an agent's name, by the order in which the agents started.
---@param number? integer
function M.agent(number)
  return number and "PhenixAgent" .. (number - 1) % #NAMES + 1 or "PhenixAgentName"
end

local function mix(base, color, share)
  local result = 0
  for _, unit in ipairs({ 65536, 256, 1 }) do
    local from, to = math.floor(base / unit) % 256, math.floor(color / unit) % 256
    result = result + math.floor(from + (to - from) * share + 0.5) * unit
  end
  return result
end

local function color(group, part)
  return vim.api.nvim_get_hl(0, { name = group, link = false })[part]
end

function M.define()
  local dark = vim.o.background ~= "light"
  local base = color("Normal", "bg") or (dark and 0x1e1e2e or 0xffffff)
  local text = color("Normal", "fg") or (dark and 0xcdd6f4 or 0x303030)
  local info = color("DiagnosticInfo", "fg") or 0x89b4fa
  local agent = color("Special", "fg") or info
  local bad = color("DiagnosticError", "fg") or 0xf38ba8
  local good = color("DiagnosticOk", "fg") or 0xa6e3a1
  local warn = color("DiagnosticWarn", "fg") or 0xf9e2af

  local groups = {
    PhenixUserMessage = { bg = mix(base, info, 0.14) },
    PhenixUserName = { fg = info, bold = true },
    PhenixAssistantName = { fg = agent, bold = true },
    PhenixReference = { link = "Visual" },
    PhenixReferenceMark = { fg = info, bold = true },

    PhenixTool = { bg = mix(base, text, 0.08) },
    PhenixToolBody = { bg = mix(base, text, 0.04) },
    PhenixToolMarker = { fg = mix(base, text, 0.45) },
    PhenixToolLabel = { fg = info, bold = true },
    PhenixToolName = { fg = text, bold = true },
    PhenixToolSubject = { link = "Directory" },
    PhenixToolCompleted = { link = "DiagnosticOk" },
    PhenixToolRunning = { link = "DiagnosticWarn" },
    PhenixToolFailed = { link = "DiagnosticError" },

    PhenixAgents = { bg = mix(base, agent, 0.16) },
    PhenixAgentsBody = { bg = mix(base, agent, 0.08) },
    PhenixAgentsText = { bg = mix(base, agent, 0.04) },
    PhenixAgentTitle = { fg = agent, bold = true },
    PhenixAgentName = { fg = text, bold = true },
    PhenixAgentMark = { fg = agent, bold = true },

    PhenixAdded = { bg = mix(base, good, 0.18) },
    PhenixRemoved = { bg = mix(base, bad, 0.18) },
    PhenixFailure = { bg = mix(base, bad, 0.12) },
    PhenixWarning = { bg = mix(base, warn, 0.10) },
  }
  for number, name in ipairs(NAMES) do
    groups["PhenixAgent" .. number] = { fg = color(name, "fg") or agent, bold = true }
  end
  for name, group in pairs(groups) do
    vim.api.nvim_set_hl(0, name, group)
  end
end

M.define()
vim.api.nvim_create_autocmd("ColorScheme", {
  group = vim.api.nvim_create_augroup("phenix-transcript-theme", { clear = true }),
  callback = M.define,
})

return M
