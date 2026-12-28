-- Usage limits from the ACP answer to the two rows above the prompt.
vim.env.TZ = "UTC"
local META = "io.github.matthis-k.phenix-ai/"
local handlers, process, asked = {}, nil, 0
local offer = { anonymous = true, provider_id = "claude-code", connection_id = "local",
  protocol_id = "claude-code", model_id = "sonnet" }
vim.fn.jobstart = function(_, options) process = options; return 21 end
vim.fn.jobstop = function() return 1 end
vim.fn.chansend = function(_, raw)
  local message = vim.json.decode(raw)
  local answer = message.id and handlers[message.method]
  if answer then
    local result, failure = answer(message.params)
    vim.schedule(function()
      process.on_stdout(21, { vim.json.encode({ jsonrpc = "2.0", id = message.id,
        result = result, error = failure }), "" })
    end)
  end
  return #raw
end
local reported, report = true, {}
handlers.initialize = function()
  local meta = {}
  meta[META .. "modelSelection"], meta[META .. "modelSwitch"] = true, true
  meta[META .. "usageReports"], meta[META .. "anonymousModels"] = reported, { offer }
  return { protocolVersion = 1, agentCapabilities = { loadSession = true, _meta = meta } }
end
handlers["_phenix/credentials/capabilities"] = function() return { profiles = {} } end
handlers["_phenix/providers/list"] = function()
  return { revision = 1, providers = { { id = "claude-code", connections = {
    { id = "local", label = "Claude plan" } } } } }
end
handlers["_phenix/providers/auth/status"] = function() return vim.empty_dict() end
local created = 0
handlers["session/new"] = function() created = created + 1; return { sessionId = "s-1" } end
handlers["_phenix/providers/usage"] = function(params)
  assert(vim.deep_equal(params, { scope = "user", provider_id = "claude-code",
    connection_id = "local", profile_id = vim.NIL }), vim.inspect(params))
  asked = asked + 1
  return report
end

local source = debug.getinfo(1, "S").source:sub(2)
local tree = dofile(vim.fs.joinpath(vim.fs.dirname(source), "tree_driver.lua"))
local runtime = require("phenix_nvim.runtime")
local usage = require("phenix_nvim.usage")
local notice
vim.notify = function(message) notice = message end
vim.o.columns = 200
vim.cmd("runtime plugin/phenix.lua")
require("phenix_nvim").setup({ command = "fake" })

local now = os.time()
local function percent(label, remaining, seconds, model)
  return { id = label, label = label, scope = "subscription", unit = "percent", limit = 100,
    remaining = remaining, resets_at = seconds and now + seconds or vim.NIL, model = model or vim.NIL }
end
local function transcript() return require("phenix_nvim.sidebar").current_surface().transcript_win end
local function session_bar()
  local win = transcript()
  return vim.api.nvim_eval_statusline(vim.wo[win].winbar, { winid = win, use_winbar = true }).str
end
local function bar()
  local win = require("phenix_nvim.sidebar").current_surface().compose_win
  local config = vim.api.nvim_win_get_config(win)
  local title = vim.tbl_map(function(part) return part[1] end, config.title or {})
  if config.title then table.insert(title, 1, config.border[2][1]) end
  return table.concat(title) .. "\n" .. vim.api.nvim_eval_statusline(vim.wo[win].winbar, { winid = win, use_winbar = true }).str
end
local function shows(text)
  assert(vim.wait(1000, function() return bar():find(text, 1, true) end, 5), text .. " in " .. bar())
end
local function start(value)
  runtime.disconnect()
  report, asked = value, 0
  if require("phenix_nvim.sidebar").current_surface() then vim.cmd("Phenix session close") end
  vim.cmd("Phenix session new")
  assert(vim.wait(1000, function() return runtime.status().connection == "ready" end, 5))
  vim.cmd("Phenix model")
  assert(vim.wait(1000, tree.open, 5))
  tree.pick("Claude plan", "sonnet")
  shows("sonnet")
end
-- Every line of a chat starts at the left edge, with one row above the prompt and with two.
local function flush(rows)
  local surface = require("phenix_nvim.sidebar").current_surface()
  local win = surface.compose_win
  assert((vim.api.nvim_win_get_config(win).title and 2 or 1) == rows, bar())
  local buffer = vim.api.nvim_win_get_buf(win)
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, { "will " .. ("x"):rep(200) })
  -- The first one places the windows, the second one draws them there.
  vim.cmd("redraw! | redraw!")
  local text = vim.fn.screenpos(win, 1, 1)
  local column = vim.fn.win_screenpos(surface.host_win)[2]
  assert(text.col == column and vim.fn.screenstring(text.row, column) == "w")
  for row = text.row - rows, text.row + 1 do
    assert(vim.fn.screenstring(row, column) ~= " ", ("row %d from the text"):format(row - text.row))
  end
  assert(vim.fn.screenstring(text.row - rows, column) == "s", "the model's first letter")
  assert(vim.fn.screenstring(text.row - rows, column + 1) == "o", "the model's second letter")
  assert(vim.fn.screenstring(vim.fn.win_screenpos(surface.transcript_win)[1], column) == "1", "the first tab")
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, {})
end
local function resize(width)
  local surface = require("phenix_nvim.sidebar").current_surface()
  vim.api.nvim_win_call(surface.host_win, function() vim.cmd("vertical resize " .. width) end)
  require("phenix_nvim.sidebar").reconcile()
  assert(vim.wait(1000, function() return vim.api.nvim_win_get_width(surface.compose_win) == width end, 5))
  for _, row in ipairs(vim.split(bar(), "\n")) do
    assert(vim.fn.strdisplaywidth(row) <= width, row)
  end
  return bar()
end

-- The limit that this model reaches first, before any prompt.
start({ reported = true, observed_at = now, windows = {
  percent("5h", 66, 3600), percent("week", 40, 86400 * 2), percent("Opus week", 0, 86400, "Opus"),
  { label = "broken" },
} })
shows("40% left")
local reset = "resets " .. os.date("%a %H:%M", now + 86400 * 2)
local wide = resize(100)
for _, text in ipairs({ "sonnet · Claude plan", "▆▆▆▆▆▆▆▆▆▆ week 40% left", reset }) do
  assert(wide:find(text, 1, true), text .. " in " .. wide)
end
-- The account has limits, not the chat: no session was needed.
assert(created == 0)
-- The list of accounts shows them as well: the first limit beside the account,
-- all of them inside. The report is recent, so nobody asks again.
vim.cmd("Phenix auth")
assert(vim.wait(1000, function()
  return tree.open() and table.concat(tree.lines(), "\n"):match("1 model +▆▆▆▆▆▆▆▆ week 40%% left")
end, 5), table.concat(tree.lines(), "\n"))
tree.enter("Claude plan")
local function inside() return vim.wo.winbar:gsub("%%#%w+#", "") end
assert(inside():find("5h 66%%", 1, true) and inside():find("Opus week limit reached", 1, true), inside())
assert(asked == 1)
-- "r" asks the provider again.
report.windows[2].remaining = 39
tree.press("r")
assert(vim.wait(1000, function()
  return inside():find("week 39%%", 1, true)
end, 5), inside())
shows("39% left")
report.windows[2].remaining, asked = 40, 1
tree.press("r")
shows("40% left")
tree.press("q")
asked = 1
-- The first prompt creates the session.
require("phenix_nvim").new_session()
assert(vim.wait(1000, function() return created == 1 end, 5))
-- Nothing is in both bars.
for _, text in ipairs({ "sonnet", "left", "resets" }) do
  assert(not session_bar():find(text, 1, true), session_bar())
end
assert(session_bar():find("● ready", 1, true) and not wide:find("ready", 1, true), session_bar())
assert(asked == 1)
-- Less room: a shorter meter, then no plan, then no limit.
assert(resize(45):find("Claude plan", 1, true) and bar():find(" ▆▆▆▆▆ ", 1, true), bar())
assert(not resize(25):find("Claude plan", 1, true) and bar():find("40% left", 1, true), bar())
assert(not resize(14):find("left", 1, true) and bar():find("sonnet", 1, true), bar())
resize(100)
vim.cmd("Phenix usage")
assert(vim.wait(1000, function() return notice and notice:find("Opus week: limit reached", 1, true) end))
assert(notice:find("5h: 66% left", 1, true) and notice:find("As of", 1, true), notice)
assert(not notice:find("broken", 1, true))

-- After a turn the numbers are read again, but not more than once a minute.
handlers["session/prompt"] = function() return { stopReason = "end_turn" } end
local function prompt()
  local done
  runtime.prompt("s-1", { { kind = "text", text = "hi" } }, function() done = true end)
  assert(vim.wait(1000, function() return done end, 5))
end
local before = asked
prompt()
vim.wait(50)
assert(asked == before)

-- A refused prompt without numbers is not given a reset time. An answer clears it.
start({ reported = false, observed_at = vim.NIL, windows = {} })
require("phenix_nvim").new_session()
assert(vim.wait(1000, function() return runtime.status().session_id == "s-1" end, 5))
vim.wait(50)
assert(not bar():find("left", 1, true) and not bar():find("limit", 1, true), bar())
flush(1)
handlers["session/prompt"] = function()
  return nil, { code = -32603, message = "Internal error", data = { usage_limit = true,
    format = "phenix.basic.error.v1", code = "ModelFailed", message = "A limit" } }
end
prompt()
shows("Usage limit reached")
assert(session_bar():find("× blocked", 1, true), session_bar())
assert(not bar():find("resets", 1, true))
vim.cmd("Phenix usage")
assert(vim.wait(1000, function() return notice:find("does not report usage limits", 1, true) end), notice)
handlers["session/prompt"] = function() return { stopReason = "end_turn" } end
prompt()
assert(not bar():find("limit", 1, true), bar())

-- An older host is never asked.
reported = nil
start({})
require("phenix_nvim").new_session()
assert(vim.wait(1000, function() return runtime.status().session_id == "s-1" end, 5))
prompt()
assert(asked == 0)

-- Which limit counts, and how it reads.
local function summary(windows, model)
  for _, window in ipairs(windows) do
    if window.model == vim.NIL then window.model = nil end
  end
  return usage.summary({ windows = windows }, model, now)
end
local soon = os.date("%H:%M", now + 60)
if os.date("%F", now) ~= os.date("%F", now + 60) then soon = os.date("%a %H:%M", now + 60) end
assert(vim.deep_equal(summary({ percent("5h", 0, 60), percent("week", 50, 600) }),
  { level = "reached", label = "5h", left = "0% left", share = 0, reset = soon }))
-- Two reached limits: the later reset decides.
assert(summary({ percent("week", 0, 86400 * 9), percent("5h", 0, 60) }).reset
  == os.date("%d %b", now + 86400 * 9))
assert(summary({ percent("5h", 20, 60) }).level == "low")
assert(summary({ percent("5h", 21, 60) }).level == "ok")
-- A limit that was reset since the report is unknown, not still reached.
assert(summary({ percent("5h", 0, -60) }) == nil)
-- Limits of other models do not matter to this one.
assert(summary({ percent("Opus week", 0, 60, "Opus") }, "Claude plan / sonnet") == nil)
assert(summary({ percent("Opus week", 0, 60, "Opus") }, "Claude plan / opus").level == "reached")
-- An amount without a size has no share, so it gets no meter.
local money = summary({ { label = "month", unit = "usd-cents", remaining = 1750 } })
assert(money.left == "$17.50 left" and money.share == nil and money.level == "ok")

-- A meter is empty or full only if the limit is. Its two parts differ in color.
local function filled(share, level)
  local parts = usage.meter({ share = share, level = level }, 10)
  assert(parts[1][2] ~= parts[2][2] and vim.fn.strchars(parts[1][1] .. parts[2][1]) == 10)
  return vim.fn.strchars(parts[1][1])
end
-- Colors come from the theme, also from what is changed right after it loads.
vim.cmd("doautocmd ColorScheme")
vim.api.nvim_set_hl(0, "Normal", { fg = 0xffffff, bg = 0x000000 })
vim.api.nvim_set_hl(0, "DiagnosticWarn", { fg = 0x804000 })
assert(vim.wait(1000, function()
  return vim.api.nvim_get_hl(0, { name = "PhenixUsageLow" }).fg == 0x201000
end, 5))
assert(filled(0, "reached") == 0 and filled(0.01, "low") == 1 and filled(0.4, "ok") == 4)
assert(filled(0.99, "ok") == 9 and filled(1, "ok") == 10)
reported = true
start({ reported = true, observed_at = now, windows = { percent("week", 1, 86400 * 2) } })
resize(100)
shows("week 1% left")
start({ reported = true, observed_at = now, windows = { percent("week", 99, 86400 * 2) } })
resize(100)
shows("week 99% left")

-- At the limit a line above the prompt says so, also in a narrow window.
start({ reported = true, observed_at = now, windows = { percent("week", 0, 86400 * 2) } })
shows("limit reached")
assert(resize(100):find("\nweek limit reached · resets " .. os.date("%a %H:%M", now + 86400 * 2)
  .. " · :Phenix model to switch", 1, true), bar())
flush(2)
assert(resize(25):find("\nlimit until", 1, true), bar())
-- The next chat draws from the same account, so it says so before it is used.
resize(100)
vim.cmd("Phenix session new")
assert(require("phenix_nvim.sidebar").current_surface().session_id == nil)
shows("week limit reached")
runtime.disconnect()

vim.env.XDG_CONFIG_HOME = vim.fn.tempname()
-- A turn that waits for usage says so and asks how the wait ends.
local managed = handlers.initialize
handlers.initialize = function(params)
  local answer = managed(params)
  answer.agentCapabilities._meta[META .. "managedSessions"] = true
  return answer
end
start({ reported = false, observed_at = vim.NIL, windows = {} })
require("phenix_nvim").new_session()
assert(vim.wait(1000, function() return runtime.status().session_id == "s-1" end, 5))
handlers["session/prompt"] = nil
runtime.prompt("s-1", { { kind = "text", text = "hi" } }, function() end)
local retry = (now + 60) * 1000
local function changed(fields)
  process.on_stdout(21, { vim.json.encode({ jsonrpc = "2.0", method = "_phenix/session/changed",
    params = vim.tbl_extend("force", { sessionId = "s-1", state = "running", model = "claude-code / sonnet",
      selection = offer, account = { provider_id = "claude-code", connection_id = "local" } }, fields) }), "" })
end
changed({})
assert(vim.wait(1000, function() return session_bar():find("working", 1, true) end, 5), session_bar())
notice = nil
changed({ state = "blocked", blocked = "usage-limit", problem = "A limit", retry_at = retry })
assert(vim.wait(1000, function() return session_bar():find("◌ waits for usage", 1, true) end, 5), session_bar())
assert(notice:find("This chat waits and tries again at " .. soon, 1, true), notice)
assert(resize(100):find(":Phenix cancel for choices", 1, true), bar())
-- The next try is not told again.
notice = nil
changed({})
changed({ state = "blocked", blocked = "usage-limit", problem = "A limit", retry_at = retry })
vim.wait(50)
assert(notice == nil, notice)
local wanted, offered
handlers["_phenix/sessions/summarize"] = function(params) wanted = params; return {} end
local pick
vim.ui.select = function(items, options, callback)
  offered = vim.tbl_map(options.format_item, items)
  callback(items[pick])
end
for index, stop in pairs({ [2] = true, [3] = false }) do
  pick, wanted = index, nil
  vim.cmd("Phenix cancel")
  assert(vim.wait(1000, function() return wanted end, 5))
  assert(vim.deep_equal(wanted, { sessionId = "s-1", stop = stop }), vim.inspect(wanted))
end
assert(#offered == 3 and offered[1] == "Stop")
handlers["_phenix/sessions/summarize"] = function() return nil, { code = -32602, message = "Invalid params",
  data = "no summary class" } end
vim.cmd("Phenix cancel")
assert(vim.wait(1000, function() return notice and notice:find(":Phenix alternatives summary", 1, true) end, 5), notice)
local stopped
handlers["session/cancel"] = function() stopped = true end
local send = vim.fn.chansend
vim.fn.chansend = function(channel, raw)
  if raw:find("session/cancel", 1, true) then stopped = true end
  return send(channel, raw)
end
pick = 1
vim.cmd("Phenix cancel")
assert(stopped)
-- Another model takes over.
changed({ model = "claude-code / opus", instead_of = "claude-code / sonnet",
  selection = vim.tbl_extend("force", offer, { model_id = "opus" }) })
assert(vim.wait(1000, function() return bar():find("opus", 1, true) end, 5), bar())
assert(notice:find("goes on with claude-code / opus", 1, true), notice)

-- The lists of models that may stand in for each other.
local alternatives = require("phenix_nvim.alternatives")
local opus = { provider_id = "claude-code", connection_id = "local", protocol_id = "claude-code",
  model_id = "opus", effort = "high" }
local gpt = { provider_id = "openai", connection_id = "chatgpt", protocol_id = "responses", model_id = "gpt" }
assert(alternatives.add(gpt, opus) == nil)
assert(alternatives.add(offer, gpt) == nil)
assert(alternatives.add(offer, opus):find("already", 1, true))
assert(alternatives.add(offer) == nil)
assert(vim.deep_equal(alternatives.read(), {
  opus = { "claude-code/local/claude-code/opus high", "openai/chatgpt/responses/gpt",
    "claude-code/local/claude-code/sonnet" },
  summary = { "claude-code/local/claude-code/sonnet" },
}), vim.inspect(alternatives.read()))
vim.fn.writefile({ '{"a": ["openai/chatgpt/gpt low"]}' }, alternatives.path())
assert(alternatives.add(opus, gpt) == nil and #alternatives.read().a == 2)
vim.fn.writefile({ "[1]" }, alternatives.path())
assert(alternatives.add(opus, gpt):find("not a JSON object", 1, true))

-- The command takes the model from the usual list and keeps the chat's model.
vim.fn.delete(alternatives.path())
vim.cmd("Phenix alternatives")
assert(vim.wait(1000, tree.open, 5))
tree.pick("Claude plan", "sonnet")
assert(vim.wait(1000, function() return notice:find(":Phenix alternatives edit", 1, true) end, 5), notice)
assert(vim.deep_equal(alternatives.read(), {
  opus = { "claude-code/local/claude-code/opus", "claude-code/local/claude-code/sonnet" } }),
  vim.inspect(alternatives.read()))
assert(bar():find("opus", 1, true), bar())
vim.cmd("Phenix alternatives edit")
assert(vim.api.nvim_buf_get_name(0) == alternatives.path())
print("Usage limits show above the prompt")
vim.cmd("qa!")
