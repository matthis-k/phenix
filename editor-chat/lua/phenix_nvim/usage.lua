-- Words for how much of its limits an account has left. The provider reports
-- the numbers; an unknown one is never estimated.
local colors = require("phenix_nvim.ui.colors")

local M = {}

---Highlight group of each level.
M.LEVELS = { ok = "DiagnosticOk", low = "DiagnosticWarn", reached = "DiagnosticError" }

-- Share left below which a limit gets attention.
local LOW = 0.2

local function level_of(part)
  return part == 0 and "reached" or part <= LOW and "low" or "ok"
end

---@class phenix.UsageWindow
---@field label string
---@field model? string applies only to models whose name contains this
---@field unit string
---@field limit? integer
---@field remaining? integer
---@field resets_at? integer Unix seconds

---@class phenix.Usage
---@field reported? boolean whether the provider reports usage; nil if not asked yet
---@field observed_at? integer
---@field windows phenix.UsageWindow[]
---@field refused? boolean the last prompt to the account failed because of a usage limit

---A time as short as it stays clear: "15:30", "Sat 05:00" or "02 Jan".
function M.reset_text(time, now)
  if os.date("%F", time) == os.date("%F", now) then return os.date("%H:%M", time) end
  return os.date(time - now < 6 * 86400 and "%a %H:%M" or "%d %b", time)
end

local function share(window)
  if window.remaining == 0 then return 0 end
  if window.limit and window.limit > 0 then return window.remaining / window.limit end
  return math.huge
end

local function amount(window, value)
  if window.unit == "usd-cents" then return string.format("$%.2f", value / 100) end
  if window.unit == "percent" then return value .. "%" end
  return value .. " " .. window.unit
end

local function left(window)
  local part = share(window)
  if part == math.huge then return amount(window, window.remaining) .. " left" end
  return math.max(1, math.floor(part * 100)) .. "% left"
end

-- After a reset the reported amount is out of date, and the new one unknown.
local function known(window, now)
  return window.remaining ~= nil and (window.resets_at == nil or window.resets_at > now)
end

local function applies(window, model)
  return window.model == nil
    or (model or ""):lower():find(window.model:lower(), 1, true) ~= nil
end

-- The limit that stops this model first. If several are reached, the one that
-- lasts longest.
local function tightest(usage, model, now)
  local found
  for _, window in ipairs(usage.windows) do
    if known(window, now) and applies(window, model) then
      if not found or share(window) < share(found)
        or (share(window) == share(found)
          and (window.resets_at or math.huge) > (found.resets_at or math.huge))
      then
        found = window
      end
    end
  end
  return found
end

---@class phenix.UsageSummary
---@field level "ok"|"low"|"reached"
---@field label? string which limit; absent if the provider only refused a prompt
---@field left? string
---@field share? number between 0 and 1; absent if the size of the limit is unknown
---@field reset? string

---The limit that this model reaches first, or nil if nothing is known.
---@param usage? phenix.Usage
---@return phenix.UsageSummary?
function M.summary(usage, model, now)
  if not usage then return nil end
  local window = tightest(usage, model, now)
  local part = window and share(window)
  if usage.refused and part ~= 0 then return { level = "reached" } end
  if not window then return nil end
  return {
    level = level_of(part),
    label = window.label,
    left = part == 0 and "0% left" or left(window),
    share = part ~= math.huge and math.min(part, 1) or nil,
    reset = window.resets_at and M.reset_text(window.resets_at, now),
  }
end

---What is left of an account, whatever the model: "week 40% left".
---@return string?
function M.short(usage, now)
  local limit = M.summary(usage, nil, now)
  if limit == nil then return nil end
  if limit.level ~= "reached" then return limit.label .. " " .. limit.left end
  return (limit.label and limit.label .. " limit" or "usage limit") .. " reached"
    .. (limit.reset and " until " .. limit.reset or "")
end

-- Not the full height of a line, so that bars in neighbouring lines stay apart.
local BLOCK = "▆"

---A bar in the color of its level, on a pale track of the same color.
---@return phenix.BarPart[] `cells` cells, or nothing if the share is unknown
function M.meter(limit, cells)
  if limit.share == nil or cells == 0 then return {} end
  -- Empty and full are exact: any rest shows, and so does any use.
  local full = math.floor(limit.share * cells + 0.5)
  if limit.share > 0 then full = math.max(1, full) end
  if limit.share < 1 then full = math.min(cells - 1, full) end
  return { { BLOCK:rep(full), M.LEVELS[limit.level] },
    { BLOCK:rep(cells - full), colors.TRACKS[M.LEVELS[limit.level]] } }
end

---Every limit of the account in one row: "5h 98% · week 92% left". A reached
---one also says until when.
---@return phenix.BarPart[]
function M.bar(usage, now)
  local parts, last = {}, nil
  for _, window in ipairs(usage.windows) do
    if known(window, now) then
      if #parts > 0 then parts[#parts + 1] = { " · ", colors.MUTED } end
      parts[#parts + 1] = { window.label .. " ", colors.MUTED }
      local part = share(window)
      local level = M.LEVELS[level_of(part)]
      if part == 0 then
        parts[#parts + 1] = { "limit reached"
          .. (window.resets_at and " until " .. M.reset_text(window.resets_at, now) or ""), level }
      else
        parts[#parts + 1] = { (left(window):gsub(" left$", "")), level }
        last = #parts
      end
    end
  end
  if last then table.insert(parts, last + 1, { " left", colors.MUTED }) end
  return parts
end

---@return string[] lines every limit of the account
function M.lines(usage, model, now)
  local name = (model or ""):match("^(.-) / ") or "This provider"
  local lines = {}
  if usage and usage.refused then
    lines[1] = "The last prompt was refused because of a usage limit"
  end
  if not usage or usage.reported == nil then
    lines[#lines + 1] = "Usage limits are not known"
  elseif not usage.reported then
    lines[#lines + 1] = name .. " does not report usage limits to Phenix"
  elseif #usage.windows == 0 then
    lines[#lines + 1] = name .. " reports no usage limits for this account"
  end
  for _, window in ipairs(usage and usage.windows or {}) do
    local text = window.label .. ": "
    if not known(window, now) then
      text = text .. "not known"
    else
      text = text .. (window.remaining == 0 and "limit reached" or left(window))
      if window.unit ~= "percent" and window.limit then
        text = text .. " (" .. amount(window, window.remaining) .. " of "
          .. amount(window, window.limit) .. ")"
      end
      if window.resets_at then text = text .. ", resets " .. M.reset_text(window.resets_at, now) end
    end
    lines[#lines + 1] = text
  end
  if #lines > 0 and usage and usage.observed_at and #usage.windows > 0 then
    lines[#lines + 1] = "As of " .. M.reset_text(usage.observed_at, now)
  end
  return lines
end

return M
