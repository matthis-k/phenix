-- An agent with managed sessions that answers from a script. The scenarios of
-- the chat run it with `nvim -l`, because a scenario has no sign-in. With the
-- argument `plan` its sessions belong to an account that has limits.
local plan = vim.list_contains(arg, "plan")
local META = "io.github.matthis-k.phenix-ai/"
local ANSWER = table.concat({
  "There are three ways:", "",
  "1. One process per session.",
  "2. One service for all of them. They share",
  "   the connections.",
  "3. Load on demand.", "",
  "I would take the second one.", "",
}, "\n")
local TASK = "Please do this: **%s**.\n\n- Look at `lua/parser.lua` first.\n- Report what you are not sure about."
local THANKS = "Thank you, that helps.\n\nI will tell the user:\n\n1. what you found\n2. what is still open"
local sessions, order = {}, {}

local function send(message)
  message.jsonrpc = "2.0"
  io.stdout:write(vim.json.encode(message), "\n")
  io.stdout:flush()
end

local function describe(session)
  return { parent = session.parent or vim.NIL, name = session.name or vim.NIL,
    state = session.state, model = "scripted", queued = 0 }
end

local function changed(session, state)
  session.state = state
  send({ method = "_phenix/session/changed",
    params = vim.tbl_extend("force", describe(session), { sessionId = session.id }) })
end

local function create(cwd, parent, name)
  local session = { id = "s-" .. (#order + 1), cwd = cwd, parent = parent, name = name,
    state = "idle", log = {} }
  sessions[session.id], order[#order + 1] = session, session
  return session
end

local function update(session, kind, content, origin)
  local value = { sessionUpdate = kind, content = content,
    _meta = origin and { [META .. "origin"] = origin } or nil }
  table.insert(session.log, value)
  if session.open then
    send({ method = "session/update", params = { sessionId = session.id, update = value } })
  end
end

local calls = 0

local function call(session, tool, input, output)
  calls = calls + 1
  local id = "call-" .. calls
  for _, value in ipairs({
    { sessionUpdate = "tool_call", toolCallId = id, title = tool .. " (local)", status = "pending",
      rawInput = input },
    { sessionUpdate = "tool_call_update", toolCallId = id, status = "completed", content = {
      { type = "content", content = { type = "text", text = output or "ok" } } } },
  }) do
    table.insert(session.log, value)
    send({ method = "session/update", params = { sessionId = session.id, update = value } })
  end
end

-- The limits belong to the account, so all sessions share them.
local refused = false

local function usage()
  return { reported = true, observed_at = os.time(), windows = {
    { label = "month", unit = "percent", limit = 100, remaining = refused and 0 or 12,
      resets_at = os.time() + 18 * 86400 },
    { label = "5h", unit = "percent", limit = 100, remaining = 95, resets_at = os.time() + 3600 },
  } }
end

local function turn(session, prompt, answer, origin)
  changed(session, "running")
  local words = ""
  for _, block in ipairs(prompt) do
    update(session, "user_message_chunk", block, origin)
    words = words .. (block.text or "")
  end
  if answer == nil then
    answer = ANSWER
    if #prompt > 1 then answer = "I see " .. (#prompt - 1) .. " pictures." end
    if words:find("split", 1, true) then answer = "I started two sessions." end
  end
  local function say(text)
    for word in text:gmatch("%S*%s*") do
      if word ~= "" then
        vim.uv.sleep(5)
        update(session, "agent_message_chunk", { type = "text", text = word })
      end
    end
  end
  if words:find("Fix", 1, true) then
    say("I read the test first.\n\n")
    call(session, "workspace-read", "tests/parser.lua", 'local parser = require("parser")\nassert(parser.sum("1 + 2 * 3") == 7)\n')
    say("\n\nNow I edit the parser.\n\n")
    call(session, "workspace-edit", { path = "lua/parser.lua",
      old = "function M.sum(text)\n  return add(text)\nend\n",
      new = "function M.sum(text)\n  -- Products first.\n  return add(multiply(text))\nend\n" }, "edited")
    call(session, "run-command", "tests", "exit: exit status: 1\nstdout:\nparser *sum* ok\nparser *product* ok\n"
      .. "\nstderr:\nlint: 1 warning\n")
    answer = "\n\nThe test passes."
  end
  local names = {}
  if session.parent == nil and words:find("split", 1, true) then
    names = { "review-parser", "write-tests" }
  end
  for _, name in ipairs(names) do
    call(session, "agent-start", { name = name, task = TASK:format(name) }, '{"started":"' .. name .. '"}')
  end
  say(answer)
  changed(session, "idle")
  local parent = { kind = "agent", session = session.id, name = "orchestrator" }
  for _, name in ipairs(names) do
    local worker = create(session.cwd, session.id, name)
    turn(worker, { { type = "text", text = TASK:format(name) } }, "Done: " .. name .. ".", parent)
    -- The report starts a turn, in which the orchestrator writes back once.
    changed(session, "running")
    update(session, "user_message_chunk", { type = "text",
      text = "Report from agent " .. name .. ":\n\nDone: " .. name .. "." },
      { kind = "agent", session = worker.id, name = name })
    call(session, "agent-message", { name = name, text = THANKS }, "sent")
    say("I thanked " .. name .. ".")
    changed(session, "idle")
  end
end

local methods = {
  initialize = function()
    local meta = { [META .. "managedSessions"] = true }
    if plan then
      meta[META .. "modelSelection"], meta[META .. "modelSwitch"] = true, true
      meta[META .. "usageReports"] = true
      meta[META .. "anonymousModels"] = { { anonymous = true, provider_id = "opencode-go",
        connection_id = "go", protocol_id = "openai", model_id = "glm-5.3-flash" } }
    end
    return { protocolVersion = 1, agentCapabilities = { loadSession = true,
      sessionCapabilities = { list = vim.empty_dict() }, promptCapabilities = { image = true },
      _meta = meta } }
  end,
  ["_phenix/credentials/capabilities"] = function() return { profiles = {} } end,
  ["_phenix/providers/list"] = function()
    return { revision = 1, providers = { { id = "opencode-go",
      connections = { { id = "go", label = "OpenCode Go" } } } } }
  end,
  ["_phenix/providers/usage"] = usage,
  ["session/new"] = function(params)
    local session = create(params.cwd)
    session.open = true
    return { sessionId = session.id }
  end,
  ["session/list"] = function()
    return { sessions = vim.tbl_map(function(session)
      return { sessionId = session.id, cwd = session.cwd, title = session.id,
        _meta = { [META .. "agent"] = describe(session) } }
    end, order) }
  end,
  ["session/load"] = function(params)
    local session = sessions[params.sessionId]
    for _, value in ipairs(session.log) do
      send({ method = "session/update", params = { sessionId = session.id, update = value,
        _meta = { [META .. "replay"] = true } } })
    end
    session.open = true
    return vim.empty_dict()
  end,
  ["session/prompt"] = function(params)
    if plan and vim.json.encode(params.prompt):find("the whole repository", 1, true) then
      refused = true
      return nil, { code = -32603, message = "Internal error", data = { usage_limit = true,
        format = "phenix.basic.error.v1", code = "ModelFailed", message = "The monthly limit is reached." } }
    end
    turn(sessions[params.sessionId], params.prompt)
    return { stopReason = "end_turn", _meta = { [META .. "turn"] = { toolCalls = 2, failedTools = 0,
      lastInputTokens = 12345, lastOutputTokens = 678 } } }
  end,
}

for line in io.lines() do
  local message = vim.json.decode(line)
  local method = methods[message.method]
  if message.id ~= nil and method ~= nil then
    local result, failure = method(message.params)
    send({ id = message.id, result = result, error = failure })
  elseif message.id ~= nil and message.method ~= nil then
    send({ id = message.id, error = { code = -32601, message = "Not in the script" } })
  end
end
