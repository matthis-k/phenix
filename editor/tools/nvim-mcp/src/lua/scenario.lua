-- Turn a scenario file into data: `nvim -l scenario.lua FILE`. The helpers only
-- describe steps. Nothing here touches the editor under test.
local file = _G.arg[1]

-- Where the scenario called a helper, for the report.
local function line()
  local level = 2
  while true do
    local caller = debug.getinfo(level, "Sl")
    if not caller or caller.source == "@" .. file then
      return caller and caller.currentline or 0
    end
    level = level + 1
  end
end

local function step(name, fields, options)
  local result = vim.tbl_extend("error", { ["do"] = name }, fields, options or {})
  return { step = result, line = line() }
end

local function condition(wanted)
  return type(wanted) == "string" and { type = "text", text = wanted } or wanted
end

local helpers = {}

function helpers.keys(keys, options)
  return step("keys", { keys = keys }, options)
end
function helpers.input(text, options)
  return step("type", { text = text }, options)
end
function helpers.click(target, options)
  return step("click", type(target) == "string" and { text = target } or { at = target }, options)
end
function helpers.scroll(at, direction, options)
  return step("scroll", { at = at, direction = direction }, options)
end
function helpers.resize(columns, rows)
  return step("resize", { size = { columns, rows } })
end
function helpers.wait(ms)
  return step("wait", { ms = ms })
end
function helpers.wait_for(wanted, options)
  return step("wait_for", { ["for"] = condition(wanted) }, options)
end
function helpers.wait_for_no(wanted, options)
  return step("wait_for", { ["for"] = condition(wanted), ["not"] = true }, options)
end
function helpers.expect(wanted)
  return step("expect", { that = condition(wanted) })
end
function helpers.expect_no(wanted)
  return step("expect", { that = condition(wanted), ["not"] = true })
end
function helpers.look(options)
  return step("look", {}, options)
end
function helpers.lua(code)
  return step("lua", { code = code })
end

-- Lists of steps may be nested, so that scenarios can share a beginning.
local function flatten(list, into)
  for _, item in ipairs(list) do
    if item.step then
      into[#into + 1] = item
    else
      flatten(item, into)
    end
  end
  return into
end

function helpers.scenario(name, steps, open)
  return { name = name, steps = flatten(steps, {}), open = open }
end

local chunk = assert(loadfile(file, "t", setmetatable(helpers, { __index = _G })))
local result = chunk()
assert(type(result) == "table" and result.steps, "a scenario file returns scenario(name, steps)")
io.stdout:write(vim.json.encode(result))
