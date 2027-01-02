---@class PhenixBarsPart
---@field text? string|number|false|fun(): string|number|false|nil
---@field hl? string|false|fun(): string|false|nil
---@field before? PhenixBarsPartValue
---@field after? PhenixBarsPartValue
---@field children? PhenixBarsPart[]|fun(): PhenixBarsPart[]
---@field child_sep? PhenixBarsPartValue
---@field enabled? boolean|fun(): boolean
---@field on_click? string|fun(): string|nil
---@field on_click_param? string|number|fun(): string|number|nil
---@field render? fun(part: PhenixBarsPart): string

---@alias PhenixBarsPartValue string|number|false|PhenixBarsPart|fun(): string|number|false|PhenixBarsPart|nil

local M = {}
local render_part

---@param value any
---@param inherited_hl? string
---@return string
local function evaluate(value, inherited_hl)
  if value == nil or value == false then
    return ""
  end
  if type(value) == "string" or type(value) == "number" then
    return tostring(value)
  end
  if type(value) == "function" then
    return evaluate(value(), inherited_hl)
  end
  if type(value) == "table" then
    return render_part(value, inherited_hl)
  end
  return tostring(value)
end

---@param target string
---@return string
local function click_target(target)
  if target == "" or target:match("^v:lua%.") then
    return target
  end
  return "v:lua.PhenixBars.click." .. target
end

render_part = function(part, inherited_hl)
  if part == nil or part == false then
    return ""
  end
  if type(part) ~= "table" then
    return evaluate(part, inherited_hl)
  end
  if part.enabled ~= nil then
    local enabled = part.enabled
    if type(enabled) == "function" then
      enabled = enabled()
    end
    if not enabled then
      return ""
    end
  end
  if type(part.render) == "function" then
    return part.render(part)
  end

  local hl = evaluate(part.hl)
  local active_hl = hl ~= "" and hl or inherited_hl
  local children = type(part.children) == "function" and part.children() or (part.children or {})
  local rendered_children = {}
  for _, child in ipairs(children) do
    local rendered = render_part(child, active_hl)
    if rendered ~= "" then
      rendered_children[#rendered_children + 1] = rendered
    end
  end

  local content = evaluate(part.text, active_hl) .. table.concat(rendered_children, evaluate(part.child_sep, active_hl))
  if content == "" then
    return ""
  end

  local body = evaluate(part.before, active_hl) .. content .. evaluate(part.after, active_hl)
  if active_hl ~= inherited_hl then
    local restore = inherited_hl and ("%#" .. inherited_hl .. "#") or "%*"
    body = "%#" .. active_hl .. "#" .. body .. restore
  end
  local target = click_target(evaluate(part.on_click))
  if target == "" then
    return body
  end

  local parameter = evaluate(part.on_click_param)
  local prefix = parameter ~= "" and string.format("%%%s@%s@", parameter, target) or string.format("%%@%s@", target)
  return prefix .. body .. "%T"
end

---@param part PhenixBarsPart|string|number|false|nil
---@return string
function M.render(part)
  return render_part(part)
end

return M
